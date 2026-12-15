//! One round of cut testing (specs/006-fit-page-limit research R5): each change alone on the
//! current copy, kept only if a fresh layout shows it helps, then the leftovers together.

use std::collections::BTreeSet;

use super::answer::Change;
use super::checks::Static;
use super::measure::{Measure, Problem};
use crate::error::Error;
use crate::review::checks::locate;

/// The copy being cut, with each line's 1-based line in the original document, so notes and
/// the report point at the original (a cut's lines all map to the first line it replaced).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    pub origin: Vec<usize>,
}

impl Draft {
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self { text: text.to_string(), origin: (1..=text.lines().count()).collect() }
    }

    /// The copy with non-overlapping replacements of (0-based start, count, new text).
    #[must_use]
    pub fn apply(&self, edits: &[(usize, usize, &str)]) -> Self {
        let lines: Vec<&str> = self.text.lines().collect();
        let mut edits = edits.to_vec();
        edits.sort_by_key(|e| e.0);
        let (mut out, mut origin): (Vec<&str>, Vec<usize>) = (Vec::new(), Vec::new());
        let mut at = 0;
        for (start, len, replace) in edits {
            out.extend(&lines[at..start]);
            origin.extend(&self.origin[at..start]);
            let new: Vec<&str> = replace.lines().collect();
            origin.extend(std::iter::repeat_n(self.origin[start], new.len()));
            out.extend(new);
            at = start + len;
        }
        out.extend(&lines[at..]);
        origin.extend(&self.origin[at..]);
        let mut text = out.join("\n");
        if self.text.ends_with('\n') && !text.is_empty() {
            text.push('\n');
        }
        Self { text, origin }
    }

    /// The original line of this copy's 1-based line `line`.
    #[must_use]
    pub fn original(&self, line: usize) -> usize {
        self.origin.get(line.wrapping_sub(1)).copied().unwrap_or(line)
    }

    fn shorts(&self, m: &Measure) -> BTreeSet<usize> {
        m.short_lines().into_iter().map(|l| self.original(l)).collect()
    }
}

/// data-model.md `Cut.verdict`. `group` numbers cuts kept only together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Kept { saved: usize, fixes: Option<&'static str>, group: Option<usize> },
    Dropped { reason: String },
}

/// data-model.md `Cut`. `line` is the original document line the change starts at, when it
/// matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cut {
    pub change: Change,
    pub round: usize,
    pub verdict: Verdict,
    pub line: Option<usize>,
}

impl Cut {
    #[must_use]
    pub fn is_kept(&self) -> bool {
        matches!(self.verdict, Verdict::Kept { .. })
    }
}

const SAVES_NO_LINE: &str = "saves no line";

fn count(m: &Measure, alone: bool) -> usize {
    m.problems.iter().filter(|p| if alone { matches!(p, Problem::Alone { .. }) } else { matches!(p, Problem::Placement { .. }) }).count()
}

/// Whether going from `before` to `after` helps: (lines saved, what it fixed), or why not.
fn judge(old: &Draft, before: &Measure, new: &Draft, after: &Measure) -> Result<(usize, Option<&'static str>), String> {
    let (s0, s1) = (old.shorts(before), new.shorts(after));
    if let Some(l) = s1.difference(&s0).next() {
        return Err(format!("leaves a short last line (line {l})"));
    }
    if count(after, false) > count(before, false) {
        return Err("breaks a placement rule".into());
    }
    if count(after, true) > count(before, true) {
        return Err("leaves a heading alone at the bottom of a page".into());
    }
    if after.lines_used > before.lines_used {
        return Err("adds a line".into());
    }
    let fixes = if s0.difference(&s1).next().is_some() {
        Some("fixes a short last line")
    } else if count(after, false) < count(before, false) {
        Some("fixes a placement rule")
    } else if count(after, true) < count(before, true) {
        Some("fixes a heading alone at the bottom of a page")
    } else {
        None
    };
    let saved = before.lines_used - after.lines_used;
    if saved == 0 && fixes.is_none() {
        return Err(SAVES_NO_LINE.into());
    }
    Ok((saved, fixes))
}

/// Where a round ends: the copy with its kept cuts, and its measure.
pub struct State {
    pub draft: Draft,
    pub measure: Measure,
    /// The next group number.
    pub groups: usize,
}

/// Applies `changes` together to the current copy and keeps them if the new layout helps.
fn try_cuts(state: &mut State, changes: &[&Change], measure: &dyn Fn(&str) -> Result<Measure, Error>) -> Result<(usize, Option<&'static str>), String> {
    let lines: Vec<&str> = state.draft.text.lines().collect();
    let mut edits = Vec::new();
    for c in changes {
        let (start, len) = locate(&c.find, &lines).ok_or("doesn't match the document")?;
        edits.push((start, len, c.replace.as_str()));
    }
    let trial = state.draft.apply(&edits);
    let after = measure(&trial.text).map_err(|e| format!("breaks the document: {e}"))?;
    let verdict = judge(&state.draft, &state.measure, &trial, &after)?;
    state.draft = trial;
    state.measure = after;
    Ok(verdict)
}

/// Runs one round's changes, which passed or failed `checks::check` on `state.draft`.
/// `measure` lays a text out and measures it.
pub fn run(state: &mut State, changes: &[Change], statics: &[Static], round: usize, measure: &dyn Fn(&str) -> Result<Measure, Error>) -> Vec<Cut> {
    let start = state.draft.clone();
    let start_lines: Vec<&str> = start.text.lines().collect();
    let mut cuts: Vec<Cut> = Vec::new();
    let mut leftovers: Vec<usize> = Vec::new();
    for (change, st) in changes.iter().zip(statics) {
        let at = st.as_ref().ok().copied().or_else(|| locate(&change.find, &start_lines));
        let line = at.map(|(s, _)| start.original(s + 1));
        let tried = match st {
            Err(reason) => Err(reason.clone()),
            Ok(_) => try_cuts(state, &[change], measure),
        };
        let verdict = match tried {
            Ok((saved, fixes)) => Verdict::Kept { saved, fixes, group: None },
            Err(reason) => {
                if reason == SAVES_NO_LINE {
                    leftovers.push(cuts.len());
                }
                Verdict::Dropped { reason }
            }
        };
        cuts.push(Cut { change: change.clone(), round, verdict, line });
    }
    // The leftovers together (clarification 3).
    if leftovers.len() >= 2 {
        let group: Vec<&Change> = leftovers.iter().map(|&i| &cuts[i].change).collect();
        if let Ok((saved, fixes)) = try_cuts(state, &group, measure) {
            state.groups += 1;
            for &i in &leftovers {
                cuts[i].verdict = Verdict::Kept { saved, fixes, group: Some(state.groups) };
            }
        }
    }
    cuts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::measure::tests::{LONG, measured, wrapping};

    fn change(find: &str, replace: &str) -> Change {
        Change { find: find.into(), replace: replace.into(), reason: "r".into() }
    }

    /// A stand-in layout: one line per 50 bytes, a short last line wherever a line says
    /// SHORT, and a broken placement rule if the text says LATE.
    fn fake(text: &str) -> Measure {
        let mut problems: Vec<Problem> = text
            .lines()
            .enumerate()
            .filter(|(_, l)| l.contains("SHORT"))
            .map(|(i, _)| Problem::Short { line: i + 1, words: "x".into() })
            .collect();
        if text.contains("ALONE") {
            problems.push(Problem::Alone { heading: "Qux".into(), page: 1 });
        }
        if text.contains("LATE") {
            problems.push(Problem::Placement { heading: "\"Qux\"".into(), page: 1, ends_on: 2, too_long: false });
        }
        Measure { lines_used: text.len() / 50, problems, items: Vec::new() }
    }


    fn state(text: &str) -> State {
        State { draft: Draft::new(text), measure: fake(text), groups: 0 }
    }

    /// Every change located, skipping the static checks (the marker words would fail them).
    fn statics(st: &State, changes: &[Change]) -> Vec<Static> {
        let lines: Vec<&str> = st.draft.text.lines().collect();
        changes.iter().map(|c| locate(&c.find, &lines).ok_or_else(|| "doesn't match the document".to_string())).collect()
    }

    fn round(st: &mut State, changes: &[Change]) -> Vec<Verdict> {
        let s = statics(st, changes);
        run(st, changes, &s, 1, &|t| Ok(fake(t))).into_iter().map(|c| c.verdict).collect()
    }

    #[test]
    fn drafts_map_lines_to_the_original() {
        let d = Draft::new("a\nb\nc\nd\n");
        let d = d.apply(&[(1, 2, "bc\n")]);
        assert_eq!((d.text.as_str(), d.origin.as_slice()), ("a\nbc\nd\n", &[1, 2, 4][..]));
        assert_eq!(d.original(3), 4);
        assert_eq!(Draft::new("x").apply(&[(0, 1, "y")]).text, "y");
    }

    #[test]
    fn kept_cuts_carry_forward_and_saving_nothing_drops() {
        let pad = "p".repeat(60);
        let mut st = state(&format!("{pad}\n- alpha beta gamma delta epsilon zeta.\n- one two.\n"));
        let v = round(&mut st, &[change("- alpha beta gamma delta epsilon zeta.", "- alpha."), change("- one two.", "- one.")]);
        assert_eq!(v[0], Verdict::Kept { saved: 1, fixes: None, group: None });
        assert_eq!(v[1], Verdict::Dropped { reason: "saves no line".into() });
        assert!(st.draft.text.contains("- alpha.\n- one two."), "the second ran on the kept copy");
    }

    #[test]
    fn a_new_short_line_or_broken_rule_drops_a_cut_that_saves() {
        let pad = "p".repeat(60);
        let mut st = state(&format!("{pad}\n- alpha beta gamma delta epsilon zeta SHORT.\n- alpha beta gamma delta epsilon zeta eta.\n"));
        let v = round(&mut st, &[change("- alpha beta gamma delta epsilon zeta eta.", "- alpha SHORT.")]);
        assert_eq!(v[0], Verdict::Dropped { reason: "leaves a short last line (line 3)".into() });
        let mut st = state(&format!("{pad}\n- alpha beta gamma delta epsilon zeta.\n- LATE beta gamma delta epsilon zeta eta theta iota.\n"));
        st.measure.problems.clear();
        st.draft.text = st.draft.text.replace("LATE", "late");
        let v = round(&mut st, &[change("- late beta gamma delta epsilon zeta eta theta iota.", "- LATE beta.")]);
        assert_eq!(v[0], Verdict::Dropped { reason: "breaks a placement rule".into() });
    }

    #[test]
    fn fixing_a_short_line_or_a_rule_helps_without_saving() {
        let mut st = state("- alpha beta SHORT.\n- LATE gamma.\n- ALONE delta.\n");
        let v = round(&mut st, &[change("- alpha beta SHORT.", "- alpha beta."), change("- LATE gamma.", "- gamma."), change("- ALONE delta.", "- delta.")]);
        assert_eq!(v[0], Verdict::Kept { saved: 0, fixes: Some("fixes a short last line"), group: None });
        assert_eq!(v[1], Verdict::Kept { saved: 0, fixes: Some("fixes a placement rule"), group: None });
        assert_eq!(v[2], Verdict::Kept { saved: 0, fixes: Some("fixes a heading alone at the bottom of a page"), group: None });
        let mut st = state(&format!("{}\n- alone delta epsilon zeta eta theta iota.\n", "p".repeat(60)));
        let v = round(&mut st, &[change("- alone delta epsilon zeta eta theta iota.", "- ALONE.")]);
        assert_eq!(v[0], Verdict::Dropped { reason: "leaves a heading alone at the bottom of a page".into() });
    }

    #[test]
    fn a_cut_that_grows_the_layout_is_dropped() {
        // Fewer words, but the stand-in layout counts bytes: longer words take more lines.
        let mut st = state(&format!("{}\n- a b c d.\n", "p".repeat(47)));
        let v = round(&mut st, &[change("- a b c d.", &format!("- {}.", "a".repeat(60)))]);
        assert_eq!(v[0], Verdict::Dropped { reason: "adds a line".into() });
    }

    #[test]
    fn leftovers_are_kept_together_only_if_together_they_help() {
        // 99 bytes is 1 line; each cut removes 25, so only both together get under 50.
        let text = format!("{}\n- aaaa bbbb cccc dddd eeee ffff.\n- gggg hhhh iiii jjjj kkkk llll.\n", "p".repeat(32));
        assert_eq!(text.len(), 99);
        let mut st = state(&text);
        let v = round(&mut st, &[change("- aaaa bbbb cccc dddd eeee ffff.", "- aaaa."), change("- gggg hhhh iiii jjjj kkkk llll.", "- gggg.")]);
        assert_eq!(v, [Verdict::Kept { saved: 1, fixes: None, group: Some(1) }, Verdict::Kept { saved: 1, fixes: None, group: Some(1) }]);
        let mut st = state(&format!("{}\n- aaaa bbbb.\n- ffff gggg.\n", "p".repeat(60)));
        let v = round(&mut st, &[change("- aaaa bbbb.", "- aaaa."), change("- ffff gggg.", "- ffff.")]);
        assert!(v.iter().all(|x| *x == Verdict::Dropped { reason: "saves no line".into() }));
        assert_eq!(st.groups, 0);
    }

    #[test]
    fn static_failures_pass_through_with_no_line() {
        let mut st = state("- a b c.\n");
        let changes = [change("- nope.", "- n.")];
        let s = statics(&st, &changes);
        let cuts = run(&mut st, &changes, &s, 2, &|t| Ok(fake(t)));
        assert_eq!(cuts[0].verdict, Verdict::Dropped { reason: "doesn't match the document".into() });
        assert_eq!((cuts[0].line, cuts[0].round), (None, 2));
    }

    #[test]
    fn a_real_layout_keeps_a_cut_that_ends_a_short_last_line() {
        let text = wrapping("aliqua.");
        let item = text.lines().nth(13).unwrap().to_string();
        let shorter = item.replacen("Lorem ipsum ", "", 1);
        let real = |t: &str| -> Result<Measure, Error> { Ok(measured(t, &[])) };
        let mut st = State { draft: Draft::new(&text), measure: measured(&text, &[]), groups: 0 };
        let changes = [change(&item, &shorter)];
        let s = super::super::checks::check(&changes, &text, &[], &[]);
        let cuts = run(&mut st, &changes, &s, 1, &real);
        assert_eq!(cuts[0].verdict, Verdict::Kept { saved: 1, fixes: Some("fixes a short last line"), group: None });
        assert_eq!(cuts[0].line, Some(14));
        assert!(st.measure.problems.is_empty());
        assert!(LONG.contains("aliqua."));
    }
}
