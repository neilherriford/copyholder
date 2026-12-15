//! The checks that need no layout (specs/006-fit-page-limit research R6). The first failure
//! decides.

use std::collections::HashSet;

use super::answer::Change;
use super::patterns::Pattern;
use crate::review::checks::{locate, never_use, strip_markup};
use crate::review::sources::NeverUse;

/// A change that passed, with the lines it replaces in the current copy (0-based start,
/// count), or the reason it was dropped.
pub type Static = Result<(usize, usize), String>;

/// The lowercase words of `text`, without markup. Numbers count as words.
#[must_use]
pub fn words(text: &str) -> Vec<String> {
    text.lines()
        .flat_map(|l| {
            strip_markup(l).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>()
        })
        .collect()
}

/// Lines of the front matter (0-based, end exclusive).
fn front_matter(doc: &[&str]) -> (usize, usize) {
    match doc.first().map(|l| l.trim_end()) {
        Some(d @ ("+++" | "---")) => doc.iter().skip(1).position(|l| l.trim_end() == d).map_or((0, doc.len()), |i| (0, i + 2)),
        _ => (0, 0),
    }
}

/// The items in `text`: a new one starts at a list marker, a heading, or after a blank line.
fn items(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut fresh = true;
    for line in text.lines() {
        let t = line.trim_start();
        if t.is_empty() {
            fresh = true;
            continue;
        }
        let starts = ["- ", "* ", "+ ", "#"].iter().any(|m| t.starts_with(m));
        match out.last_mut() {
            Some(last) if !fresh && !starts => {
                last.push('\n');
                last.push_str(line);
            }
            _ => out.push(line.to_string()),
        }
        fresh = false;
    }
    out
}

/// The first word of `replace` that isn't in `find`, allowing a pattern's short words where
/// `find` has its long wording (clarification 1).
fn new_word(find: &str, replace: &str, patterns: &[Pattern]) -> Option<String> {
    let old = words(find);
    let joined = format!(" {} ", old.join(" "));
    let mut allowed: HashSet<String> = old.into_iter().collect();
    for p in patterns {
        if joined.contains(&format!(" {} ", words(&p.long).join(" "))) {
            allowed.extend(words(&p.short));
        }
    }
    let original = replace.lines().flat_map(|l| strip_markup(l).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>());
    original.into_iter().find(|w| !allowed.contains(&w.to_lowercase()))
}

fn verdict(change: &Change, doc: &[&str], taken: &[(usize, usize)], patterns: &[Pattern], never: &[NeverUse]) -> Static {
    let Some((start, len)) = locate(&change.find, doc) else {
        let lines: Vec<&str> = change.find.lines().collect();
        let many = !lines.is_empty() && lines.len() <= doc.len() && doc.windows(lines.len()).filter(|w| *w == lines.as_slice()).count() > 1;
        return Err(if many { "matches more than one place; include a neighboring line".into() } else { "doesn't match the document".into() });
    };
    if taken.iter().any(|&(s, l)| start < s + l && s < start + len) {
        return Err("overlaps another change".into());
    }
    let (fs, fe) = front_matter(doc);
    if start < fe && fs < start + len {
        return Err("touches the front matter".into());
    }
    if doc[start..start + len].iter().any(|l| l.trim_start().starts_with('|')) {
        return Err("touches a table".into());
    }
    if change.find.lines().eq(change.replace.lines()) {
        return Err("changes nothing".into());
    }
    let (old, new) = (items(&change.find), items(&change.replace));
    if new.len() < old.len() || new.iter().any(|i| words(i).is_empty()) || words(&change.replace).is_empty() {
        return Err("removes a whole item".into());
    }
    if new.len() > old.len() {
        return Err("splits an item".into());
    }
    if let Some(w) = new_word(&change.find, &change.replace, patterns) {
        return Err(format!("\"{w}\" isn't in the line it replaces"));
    }
    let old_lines: HashSet<&str> = change.find.lines().collect();
    let added: Vec<&str> = change.replace.lines().filter(|l| !old_lines.contains(l)).collect();
    if let Some(reason) = never_use(never, &added) {
        return Err(reason);
    }
    Ok((start, len))
}

/// Checks each change against the current copy, in order.
#[must_use]
pub fn check(changes: &[Change], doc: &str, patterns: &[Pattern], never: &[NeverUse]) -> Vec<Static> {
    let lines: Vec<&str> = doc.lines().collect();
    let mut taken = Vec::new();
    changes
        .iter()
        .map(|c| {
            let v = verdict(c, &lines, &taken, patterns, never);
            if let Ok(at) = v {
                taken.push(at);
            }
            v
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "+++\nname = \"Foo Bar\"\n+++\n# Experience\n\n- Built the payments ledger in order to reconcile accounts.\n- Mentored four engineers.\n\nRan the on-call rotation\nfor two teams.\n\n| Foo: | bar |\n|---|---|\n";

    fn change(find: &str, replace: &str) -> Change {
        Change { find: find.into(), replace: replace.into(), reason: "r".into() }
    }

    fn one(find: &str, replace: &str) -> Static {
        let pats = [Pattern { long: "in order to".into(), short: "to".into(), saved: None, file: "b".into() }];
        let never = [NeverUse { item: "Kubernetes".into(), file: "bank/bullets.markdown".into() }];
        check(&[change(find, replace)], DOC, &pats, &never).remove(0)
    }

    #[test]
    fn a_plain_cut_passes() {
        assert_eq!(one("- Mentored four engineers.", "- Mentored engineers."), Ok((6, 1)));
        assert_eq!(one("Ran the on-call rotation\nfor two teams.", "Ran on-call for two teams."), Ok((8, 2)));
    }

    #[test]
    fn each_rule_drops_with_its_reason() {
        for (find, replace, reason) in [
            ("- Mentored five engineers.", "- Mentored.", "doesn't match the document"),
            ("", "- Mentored.", "doesn't match the document"),
            ("name = \"Foo Bar\"", "name = \"Foo\"", "touches the front matter"),
            ("| Foo: | bar |", "| Foo: | b |", "touches a table"),
            ("- Mentored four engineers.", "- Mentored four engineers.", "changes nothing"),
            ("- Mentored four engineers.", "", "removes a whole item"),
            ("- Mentored four engineers.", "- **", "removes a whole item"),
            ("- Built the payments ledger in order to reconcile accounts.\n- Mentored four engineers.", "- Built the payments ledger.", "removes a whole item"),
            ("- Mentored four engineers.", "- Mentored four\n- engineers.", "splits an item"),
            ("- Mentored four engineers.", "- Mentored six engineers.", "\"six\" isn't in the line it replaces"),
            ("- Mentored four engineers.", "- Mentored Kubernetes engineers.", "\"Kubernetes\" isn't in the line it replaces"),
        ] {
            assert_eq!(one(find, replace), Err(reason.to_string()), "{find} → {replace}");
        }
    }

    #[test]
    fn items_split_at_blank_lines() {
        let doc = "One two three.\n\nFour five six.\n";
        assert_eq!(check(&[change(doc.trim_end(), "One two.\n\nFour five.")], doc, &[], &[])[0], Ok((0, 3)));
        assert_eq!(check(&[change(doc.trim_end(), "One two.")], doc, &[], &[])[0], Err("removes a whole item".into()));
    }

    #[test]
    fn a_find_that_matches_twice_says_so() {
        let v = check(&[change("- Foo bar baz.", "- Foo baz.")], "- Foo bar baz.\n- Foo bar baz.\n", &[], &[]);
        assert_eq!(v[0], Err("matches more than one place; include a neighboring line".into()));
    }

    #[test]
    fn never_use_applies_to_words_already_there() {
        let doc = "- Ran Kubernetes clusters for the team.\n";
        let never = [NeverUse { item: "Kubernetes".into(), file: "bank/bullets.markdown".into() }];
        let v = check(&[change("- Ran Kubernetes clusters for the team.", "- Ran Kubernetes clusters.")], doc, &[], &never);
        assert_eq!(v[0], Err("contains NEVER USE item \"Kubernetes\" (bank/bullets.markdown)".into()));
    }

    #[test]
    fn a_patterns_short_words_are_allowed_only_with_its_long_form() {
        let doc = "- Built the ledger in order to reconcile.\n- Built the ledger so as to reconcile.\n";
        let pats = [Pattern { long: "in order to".into(), short: "for".into(), saved: None, file: "b".into() }];
        let v = check(
            &[
                change("- Built the ledger in order to reconcile.", "- Built the ledger for reconciling."),
                change("- Built the ledger so as to reconcile.", "- Built the ledger for reconciling."),
            ],
            doc,
            &pats,
            &[],
        );
        assert_eq!(v[0], Err("\"reconciling\" isn't in the line it replaces".into()));
        let v = check(&[change("- Built the ledger in order to reconcile.", "- Built the ledger for reconcile.")], doc, &pats, &[]);
        assert_eq!(v[0], Ok((0, 1)));
        let v = check(&[change("- Built the ledger so as to reconcile.", "- Built the ledger for reconcile.")], doc, &pats, &[]);
        assert_eq!(v[0], Err("\"for\" isn't in the line it replaces".into()));
    }

    #[test]
    fn overlapping_changes_and_case_and_punctuation() {
        let v = check(
            &[change("- Mentored four engineers.", "- Mentored engineers."), change("- Mentored four engineers.\n", "- Mentored.")],
            DOC,
            &[],
            &[],
        );
        assert_eq!(v[1], Err("overlaps another change".into()));
        assert_eq!(one("- Mentored four engineers.", "- mentored FOUR engineers"), Ok((6, 1)));
        assert_eq!(words("- **Built** the [ledger](x), 1970."), ["built", "the", "ledger", "1970"]);
    }
}
