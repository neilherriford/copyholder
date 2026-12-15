//! What is wrong with a layout (specs/006-fit-page-limit research R1–R3): lines over the page
//! limit, short last lines, broken keep-on-page rules and headings alone at the bottom of a
//! page. Everything comes from the same layout `render` makes.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use crate::document::{BlockKind, Document, plain};
use crate::error::Error;
use crate::layout::faces::Fonts;
use crate::layout::paginate::{self, Layout, LineKind, PlacedLine};
use crate::template::Template;
use crate::template::lookup::Locations;
use crate::template::schema::KeepOnPage;

/// The most words a short last line holds.
const SHORT_WORDS: usize = 2;

/// data-model.md `Problem`. Lines are 1-based lines of the text that was measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Over { lines: usize, limit: usize },
    Short { line: usize, words: String },
    /// `too_long`: the section can't fit on one page, so cuts can't fix it.
    Placement { heading: String, page: usize, ends_on: usize, too_long: bool },
    Alone { heading: String, page: usize },
    /// A warning, not something to fix.
    RuleSkipped { heading: String, child: Option<usize> },
}

impl Problem {
    /// Whether cuts might fix it.
    #[must_use]
    pub fn fixable(&self) -> bool {
        match self {
            Self::Over { .. } | Self::Short { .. } | Self::Alone { .. } => true,
            Self::Placement { too_long, .. } => !too_long,
            Self::RuleSkipped { .. } => false,
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Over { lines, limit } => {
                write!(f, "{lines} line{} over the {limit}-page limit", if *lines == 1 { "" } else { "s" })
            }
            Self::Short { line, words } => write!(f, "line {line} ends in a short last line (\"{words}\")"),
            Self::Placement { heading, page, ends_on, too_long } => {
                write!(f, "{heading} ends on page {ends_on}, not {page}")?;
                if *too_long {
                    write!(f, " (it is too long for one page; cuts can't fix this)")?;
                }
                Ok(())
            }
            Self::Alone { heading, page } => write!(f, "heading \"{heading}\" is alone at the bottom of page {page}"),
            Self::RuleSkipped { heading, child: None } => write!(f, "keep-on-page heading \"{heading}\" isn't in the document"),
            Self::RuleSkipped { heading, child: Some(n) } => {
                write!(f, "keep-on-page heading \"{heading}\" has no subsection {n}")
            }
        }
    }
}

/// A paragraph or bullet that takes more than one line: where trimming can save a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    /// The document line it starts on.
    pub line: usize,
    /// How many lines it takes.
    pub lines: usize,
    /// How many words and characters its last line holds.
    pub last_words: usize,
    pub last_chars: usize,
}

/// data-model.md `Measure`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Measure {
    /// Placed lines other than the header and the running header.
    pub lines_used: usize,
    pub problems: Vec<Problem>,
    /// Every item of two or more lines, fewest last-line words first.
    pub items: Vec<Item>,
}

impl Measure {
    #[must_use]
    pub fn over(&self) -> Option<usize> {
        self.problems.iter().find_map(|p| match p {
            Problem::Over { lines, .. } => Some(*lines),
            _ => None,
        })
    }

    /// The document lines that end in a short last line.
    #[must_use]
    pub fn short_lines(&self) -> Vec<usize> {
        self.problems
            .iter()
            .filter_map(|p| match p {
                Problem::Short { line, .. } => Some(*line),
                _ => None,
            })
            .collect()
    }

    /// How many placement and lone-heading problems there are.
    #[must_use]
    pub fn placement(&self) -> usize {
        self.problems.iter().filter(|p| matches!(p, Problem::Placement { .. } | Problem::Alone { .. })).count()
    }

    #[must_use]
    pub fn fixable(&self) -> bool {
        self.problems.iter().any(Problem::fixable)
    }

    /// The `before:` or `after:` summary (contracts/cli.md "Output").
    #[must_use]
    pub fn summary(&self, limit: Option<usize>) -> String {
        let mut parts = vec![match (self.over(), limit) {
            (Some(n), Some(limit)) => Problem::Over { lines: n, limit }.to_string(),
            (None, Some(limit)) => format!("fits in {limit} page{}", if limit == 1 { "" } else { "s" }),
            (_, None) => "no page limit".to_string(),
        }];
        let short = self.short_lines();
        if !short.is_empty() {
            let lines: Vec<String> = short.iter().map(ToString::to_string).collect();
            let s = if short.len() == 1 { "" } else { "s" };
            parts.push(format!("{} short last line{s} (line{s} {})", short.len(), lines.join(", ")));
        }
        for p in &self.problems {
            if matches!(p, Problem::Placement { .. } | Problem::Alone { .. }) {
                parts.push(p.to_string());
            }
        }
        parts.join("; ")
    }
}

/// Lays out `text` as the document at `path`, as `render` would.
///
/// # Errors
/// Document, template or layout errors.
pub fn layout(path: &Path, text: &str, locations: &Locations, fonts: &Fonts) -> Result<(Document, Template, Layout), Error> {
    let (doc, _, template) = crate::render::prepare(path, text, locations)?;
    let layout = paginate::layout(&doc, &template, fonts)?;
    Ok((doc, template, layout))
}

fn body(line: &PlacedLine) -> bool {
    !matches!(line.kind, LineKind::Header | LineKind::Running)
}

/// Measures a layout (research R2), with the template's keep-on-page rules (R3).
#[must_use]
pub fn measure(layout: &Layout, doc: &Document, limit: Option<usize>, rules: &[KeepOnPage]) -> Measure {
    let mut problems = Vec::new();
    if let (Some(lines), Some(limit)) = (layout.overflow_lines, limit) {
        problems.push(Problem::Over { lines, limit });
    }
    let placed: Vec<(usize, &PlacedLine)> =
        layout.pages.iter().enumerate().flat_map(|(i, p)| p.lines.iter().filter(|l| body(l)).map(move |l| (i + 1, l))).collect();
    // Short last lines, by item.
    let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
    let mut items = Vec::new();
    for (_, l) in &placed {
        if let (Some(o), LineKind::Paragraph | LineKind::Bullet) = (l.origin, &l.kind) {
            *counts.entry(o.line).or_default() += 1;
            if o.last && counts[&o.line] >= 2 {
                let text = l.line.text();
                let words: Vec<&str> = text.split_whitespace().collect();
                items.push(Item { line: o.line, lines: counts[&o.line], last_words: words.len(), last_chars: text.trim().chars().count() });
                if words.len() <= SHORT_WORDS {
                    problems.push(Problem::Short { line: o.line, words: words.join(" ") });
                }
            }
        }
    }
    items.sort_by_key(|i| (i.last_words, i.line));
    for rule in rules {
        problems.extend(placement(rule, doc, &placed));
    }
    // A heading that is the last body line on its page, with more pages after it.
    for (i, page) in layout.pages.iter().enumerate() {
        let last = page.lines.iter().rev().find(|l| body(l) && l.kind != LineKind::Closing);
        if let Some(l) = last
            && matches!(l.kind, LineKind::Heading(_))
            && i + 1 < layout.pages.len()
        {
            problems.push(Problem::Alone { heading: l.line.text(), page: i + 1 });
        }
    }
    Measure { lines_used: placed.len(), problems, items }
}

/// The section a rule names: (its heading's text, first line, the line after it ends).
fn section(rule: &KeepOnPage, doc: &Document) -> Option<(String, usize, usize)> {
    let headings: Vec<(u8, String, usize)> = doc
        .blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Heading { level, text } => Some((*level, plain(text), b.line)),
            _ => None,
        })
        .collect();
    let at = headings.iter().position(|(_, t, _)| t.trim().eq_ignore_ascii_case(rule.heading.trim()))?;
    let level = headings[at].0;
    let end_of = |i: usize, level: u8| headings[i + 1..].iter().find(|(l, _, _)| *l <= level).map_or(usize::MAX, |h| h.2);
    match rule.child {
        None => Some((format!("\"{}\"", headings[at].1), headings[at].2, end_of(at, level))),
        Some(n) => {
            let end = end_of(at, level);
            let children: Vec<usize> =
                (at + 1..headings.len()).take_while(|&i| headings[i].2 < end).filter(|&i| headings[i].0 == level + 1).collect();
            let i = *children.get(n - 1)?;
            Some((format!("\"{}\" ({}, child {n})", headings[i].1, headings[at].1), headings[i].2, end_of(i, level + 1)))
        }
    }
}

fn placement(rule: &KeepOnPage, doc: &Document, placed: &[(usize, &PlacedLine)]) -> Option<Problem> {
    let Some((heading, start, end)) = section(rule, doc) else {
        return Some(Problem::RuleSkipped { heading: rule.heading.clone(), child: rule.child });
    };
    let inside: Vec<(usize, &PlacedLine)> =
        placed.iter().copied().filter(|(_, l)| l.origin.is_some_and(|o| o.line >= start && o.line < end)).collect();
    let ends_on = inside.last()?.0;
    if ends_on <= rule.page {
        return None;
    }
    // More lines than any page holds can't end on one page, whatever is cut before it.
    let most = (1..=ends_on).map(|p| placed.iter().filter(|(q, _)| *q == p).count()).max().unwrap_or(0);
    let too_long = inside.len() > most;
    Some(Problem::Placement { heading, page: rule.page, ends_on, too_long })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const FRONT: &str = "+++\nname = \"Foo Bar\"\ntitle = \"Baz Engineer\"\ncity = \"CITY\"\nstate = \"ST\"\n\
        email = \"first.last@example.com\"\nphone = \"212-555-1212\"\nlinkedin = \"linkedin.com/in/foo-bar\"\n\
        github = \"github.com/foobar\"\ntype = \"resume\"\n+++\n";
    pub(crate) const LONG: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.";

    pub(crate) fn measured(text: &str, rules: &[KeepOnPage]) -> Measure {
        let (doc, t, l) = layout(Path::new("resume.markdown"), text, &Locations::default(), &Fonts::load()).unwrap();
        measure(&l, &doc, t.settings.page_limit, rules)
    }

    /// The last placed line of the first item at document line `line`.
    pub(crate) fn last_line(text: &str, line: usize) -> String {
        let (_, _, l) = layout(Path::new("resume.markdown"), text, &Locations::default(), &Fonts::load()).unwrap();
        let lines: Vec<&PlacedLine> = l.pages.iter().flat_map(|p| &p.lines).filter(|x| x.origin.is_some_and(|o| o.line == line)).collect();
        assert!(lines.len() >= 2, "item at line {line} takes one line");
        lines.last().unwrap().line.text()
    }

    /// A resume with one bullet, at line 14, that wraps and leaves exactly `tail` on its last
    /// line: the start is widened word by word until it does.
    pub(crate) fn wrapping(tail: &str) -> String {
        let pool: Vec<&str> = LONG.split(' ').cycle().take(60).collect();
        for n in 1..pool.len() {
            let text = format!("{FRONT}# Profile\n\n- {} {tail}\n", pool[..n].join(" "));
            let (_, _, l) = layout(Path::new("resume.markdown"), &text, &Locations::default(), &Fonts::load()).unwrap();
            let lines: Vec<&PlacedLine> = l.pages[0].lines.iter().filter(|x| x.origin.is_some_and(|o| o.line == 14)).collect();
            if lines.len() == 2 && lines[1].line.text() == tail {
                return text;
            }
        }
        panic!("no wrapping bullet for {tail}");
    }

    #[test]
    fn over_equals_renders_count() {
        let text = format!("{FRONT}# Profile\n\n{}", format!("{LONG}\n\n").repeat(60));
        let (doc, t, l) = layout(Path::new("resume.markdown"), &text, &Locations::default(), &Fonts::load()).unwrap();
        let m = measure(&l, &doc, t.settings.page_limit, &[]);
        assert_eq!(m.over(), l.overflow_lines);
        assert!(m.over().unwrap() > 0);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("resume.markdown");
        std::fs::write(&path, &text).unwrap();
        let Err(Error::OverLimit { lines, .. }) = crate::render::render_with(&path, &mut crate::render::tests::ctx()) else { panic!() };
        assert_eq!(Some(lines), m.over(), "SC-005");
        assert!(m.summary(Some(2)).starts_with(&format!("{lines} lines over the 2-page limit")), "{}", m.summary(Some(2)));
    }

    #[test]
    fn short_last_lines() {
        let one = wrapping("aliqua.");
        assert_eq!(last_line(&one, 14), "aliqua.");
        let m = measured(&one, &[]);
        assert_eq!(m.problems, [Problem::Short { line: 14, words: "aliqua.".into() }]);
        assert_eq!(m.items, [Item { line: 14, lines: 2, last_words: 1, last_chars: 7 }]);
        assert_eq!(m.summary(Some(2)), "fits in 2 pages; 1 short last line (line 14)");
        assert_eq!(m.problems[0].to_string(), "line 14 ends in a short last line (\"aliqua.\")");
        assert_eq!(measured(&wrapping("magna aliqua."), &[]).short_lines(), [14]);
        assert!(measured(&wrapping("dolore magna aliqua."), &[]).short_lines().is_empty(), "three words aren't short");
        let para = wrapping("aliqua.").replace("- ", "");
        assert_eq!(measured(&para, &[]).short_lines(), [14], "paragraphs too");
        let one_line = measured(&format!("{FRONT}# Profile\n\n- Foo.\n"), &[]);
        assert!(one_line.problems.is_empty() && one_line.items.is_empty(), "a one-line item never is");
    }

    #[test]
    fn lines_used_excludes_the_header_and_equal_text_measures_equal() {
        let text = format!("{FRONT}# Profile\n\n- Foo bar.\n");
        let m = measured(&text, &[]);
        assert_eq!(m.lines_used, 2);
        assert_eq!(m, measured(&text, &[]));
        assert_eq!(Measure::default().summary(None), "no page limit");
    }

    fn rule(heading: &str, child: Option<usize>, page: usize) -> KeepOnPage {
        KeepOnPage { heading: heading.into(), child, page }
    }

    /// A profile of `n` paragraphs, then Experience with a first job of `job` paragraphs and a
    /// second job.
    fn jobs(n: usize, job: usize) -> String {
        let p = |k: usize, tag: &str| (0..k).map(|i| tag.to_string() + &i.to_string() + " " + LONG + "\n\n").collect::<String>();
        format!("{FRONT}# Profile\n\n{}# Experience\n\n## Qux Corp\n\n{}## Corge Systems\n\n- Foo.\n", p(n, "Bar"), p(job, "Baz"))
    }

    #[test]
    fn keep_on_page_held_and_broken() {
        let first = [rule("experience", Some(1), 1)];
        assert!(measured(&jobs(2, 4), &first).problems.iter().all(|p| !matches!(p, Problem::Placement { .. })));
        let m = measured(&jobs(12, 6), &first);
        let p = m.problems.iter().find(|p| matches!(p, Problem::Placement { .. })).expect("broken");
        assert_eq!(*p, Problem::Placement { heading: "\"Qux Corp\" (Experience, child 1)".into(), page: 1, ends_on: 2, too_long: false });
        assert!(p.fixable());
        assert!(m.summary(Some(2)).contains("; \"Qux Corp\" (Experience, child 1) ends on page 2, not 1"), "{}", m.summary(Some(2)));
        // The whole section, by heading alone.
        let m = measured(&jobs(12, 6), &[rule("Experience", None, 1)]);
        assert!(m.problems.iter().any(|p| matches!(p, Problem::Placement { heading, .. } if heading == "\"Experience\"")));
    }

    #[test]
    fn a_section_too_long_for_a_page_cant_be_fixed() {
        let m = measured(&jobs(2, 50), &[rule("Experience", Some(1), 1)]);
        let p = m.problems.iter().find(|p| matches!(p, Problem::Placement { .. })).unwrap();
        assert!(matches!(p, Problem::Placement { too_long: true, .. }) && !p.fixable(), "{p:?}");
        assert!(p.to_string().ends_with("(it is too long for one page; cuts can't fix this)"));
    }

    #[test]
    fn missing_headings_and_children_are_skipped() {
        let m = measured(&jobs(1, 1), &[rule("Projects", None, 1), rule("Experience", Some(3), 1)]);
        let skipped: Vec<String> = m.problems.iter().filter(|p| !p.fixable()).map(ToString::to_string).collect();
        assert_eq!(skipped, ["keep-on-page heading \"Projects\" isn't in the document", "keep-on-page heading \"Experience\" has no subsection 3"]);
        assert!(!m.fixable());
    }

    #[test]
    fn a_heading_alone_at_the_bottom_of_a_page() {
        use crate::layout::justify::Line;
        use crate::layout::paginate::{Origin, Page};
        let placed = |kind: LineKind, line: usize| PlacedLine { kind, style: String::new(), x: 0.0, baseline: 0.0, line: Line::default(), origin: Some(Origin { line, last: true }) };
        let layout = Layout {
            width: 612.0,
            height: 792.0,
            pages: vec![Page { lines: vec![placed(LineKind::Paragraph, 1), placed(LineKind::Heading(2), 3)] }, Page { lines: vec![placed(LineKind::Paragraph, 5)] }],
            overflow_lines: None,
            warnings: Vec::new(),
        };
        let doc = Document::parse(Path::new("d.md"), "x\n").unwrap();
        let m = measure(&layout, &doc, None, &[]);
        assert_eq!(m.problems, [Problem::Alone { heading: String::new(), page: 1 }]);
        assert_eq!(m.placement(), 1);
        assert!(m.summary(None).contains("is alone at the bottom of page 1"));
    }
}
