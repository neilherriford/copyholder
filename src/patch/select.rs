//! `apply -i`: a patch's change blocks, and the patch reduced to the accepted ones
//! (specs/004-view-apply research R4).

use std::fmt::Write;

use crate::patch::notes;

/// A run of removed and added lines inside a hunk (data-model.md `ChangeBlock`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeBlock {
    /// The file the block changes, as the `+++` line names it.
    pub file: String,
    /// The first old line the block touches (for an insertion, the line it follows).
    pub old_start: usize,
    pub removed: Vec<String>,
    pub added: Vec<String>,
    /// The review note for the block, if the patch has notes.
    pub note: Option<String>,
}

/// One line of a hunk, with its line ending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Context,
    Removed,
    Added,
    /// `\ No newline at end of file`, belonging to the line before it.
    Marker,
}

struct Hunk<'a> {
    old_start: usize,
    new_start: usize,
    tail: &'a str,
    lines: Vec<(Kind, &'a str)>,
}

struct Section<'a> {
    header: Vec<&'a str>,
    file: String,
    hunks: Vec<Hunk<'a>>,
}

fn parse_range(range: &str) -> Option<(usize, usize)> {
    match range.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((range.parse().ok()?, 1)),
    }
}

/// `@@ -a,b +c,d @@ tail` → (a, b, c, d, tail).
fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize, &str)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, tail) = rest.split_once(" @@")?;
    let (old_start, old_count) = parse_range(old)?;
    let (new_start, new_count) = parse_range(new)?;
    Some((old_start, old_count, new_start, new_count, tail))
}

fn file_name(plus_line: &str) -> String {
    let name = plus_line.trim_start_matches("+++ ").trim_end();
    name.strip_prefix("b/").unwrap_or(name).to_string()
}

fn parse(diff: &str) -> Vec<Section<'_>> {
    let mut sections: Vec<Section<'_>> = Vec::new();
    let mut header: Vec<&str> = Vec::new();
    let (mut old_left, mut new_left) = (0usize, 0usize);
    for line in diff.split_inclusive('\n') {
        let in_hunk = old_left > 0 || new_left > 0;
        if in_hunk || line.starts_with('\\') {
            let kind = match line.as_bytes().first() {
                Some(b'-') => Kind::Removed,
                Some(b'+') => Kind::Added,
                Some(b'\\') => Kind::Marker,
                _ => Kind::Context,
            };
            match kind {
                Kind::Removed => old_left = old_left.saturating_sub(1),
                Kind::Added => new_left = new_left.saturating_sub(1),
                Kind::Context => {
                    old_left = old_left.saturating_sub(1);
                    new_left = new_left.saturating_sub(1);
                }
                Kind::Marker => {}
            }
            if let Some(hunk) = sections.last_mut().and_then(|s| s.hunks.last_mut()) {
                hunk.lines.push((kind, line));
            }
            continue;
        }
        if let Some((old_start, old_count, new_start, new_count, tail)) = parse_hunk_header(line) {
            if !header.is_empty() || sections.is_empty() {
                let file = header.iter().find(|l| l.starts_with("+++ ")).map_or_else(String::new, |l| file_name(l));
                sections.push(Section { header: std::mem::take(&mut header), file, hunks: Vec::new() });
            }
            if let Some(section) = sections.last_mut() {
                section.hunks.push(Hunk { old_start, new_start, tail, lines: Vec::new() });
            }
            (old_left, new_left) = (old_count, new_count);
        } else {
            header.push(line);
        }
    }
    sections
}

fn content(line: &str) -> String {
    line[1..].trim_end_matches(['\n', '\r']).to_string()
}

/// Every change block of a patch, in order, each with its review note.
#[must_use]
pub fn blocks(patch: &str) -> Vec<ChangeBlock> {
    let (notes, diff) = notes::split(patch);
    let mut out = Vec::new();
    for section in parse(diff) {
        for hunk in &section.hunks {
            let mut old_line = hunk.old_start;
            let mut current: Option<ChangeBlock> = None;
            for (kind, line) in &hunk.lines {
                match kind {
                    Kind::Context => {
                        out.extend(current.take());
                        old_line += 1;
                    }
                    Kind::Removed | Kind::Added => {
                        let block = current.get_or_insert_with(|| ChangeBlock {
                            file: section.file.clone(),
                            old_start: old_line.max(1),
                            removed: Vec::new(),
                            added: Vec::new(),
                            note: notes.as_ref().and_then(|n| n.for_line(&section.file, old_line.max(1))).map(str::to_string),
                        });
                        if *kind == Kind::Removed {
                            block.removed.push(content(line));
                            old_line += 1;
                        } else {
                            block.added.push(content(line));
                        }
                    }
                    Kind::Marker => {}
                }
            }
            out.extend(current);
        }
    }
    out
}

/// The patch with only the accepted blocks (by position in [`blocks`]); `None` if none was.
/// A declined block keeps the text the file has now as context: its removed lines, or with
/// `reverse` (the patch already applied) its added lines; the other side is dropped.
#[must_use]
pub fn reduce(patch: &str, accepted: &[bool], reverse: bool) -> Option<String> {
    let (_, diff) = notes::split(patch);
    let mut out = String::new();
    let mut index = 0;
    let mut any = false;
    for section in parse(diff) {
        let mut body = String::new();
        // How far earlier hunks moved each side's line numbers, against the original patch.
        let (mut old_shift, mut new_shift) = (0isize, 0isize);
        for hunk in &section.hunks {
            let reduced = reduce_hunk(hunk, accepted, &mut index, reverse);
            if reduced.kept {
                let old_start = hunk.old_start.saturating_add_signed(old_shift);
                let new_start = hunk.new_start.saturating_add_signed(new_shift);
                let _ = write!(body, "@@ -{old_start},{} +{new_start},{} @@{}", reduced.old_count, reduced.new_count, hunk.tail);
                body.push_str(&reduced.lines);
            }
            old_shift += signed(reduced.old_count) - signed(reduced.original_old);
            new_shift += signed(reduced.new_count) - signed(reduced.original_new);
        }
        if !body.is_empty() {
            any = true;
            out.extend(section.header.iter().copied());
            out.push_str(&body);
        }
    }
    any.then_some(out)
}

/// One hunk rebuilt with only its accepted blocks.
struct Reduced {
    lines: String,
    /// Whether any block in it was accepted.
    kept: bool,
    old_count: usize,
    new_count: usize,
    original_old: usize,
    original_new: usize,
}

fn signed(n: usize) -> isize {
    isize::try_from(n).unwrap_or(isize::MAX)
}

/// Rebuilds one hunk with only the accepted blocks.
fn reduce_hunk(hunk: &Hunk<'_>, accepted: &[bool], index: &mut usize, reverse: bool) -> Reduced {
    let kept_side = if reverse { Kind::Added } else { Kind::Removed };
    let mut lines = String::new();
    let (mut kept, mut in_block, mut take) = (false, false, false);
    let (mut old_count, mut new_count) = (0, 0);
    let mut last_dropped = false;
    let (mut original_old, mut original_new) = (0, 0);
    for (kind, line) in &hunk.lines {
        match kind {
            Kind::Context => {
                in_block = false;
                lines.push_str(line);
                (old_count, new_count) = (old_count + 1, new_count + 1);
                (original_old, original_new) = (original_old + 1, original_new + 1);
                last_dropped = false;
            }
            Kind::Removed | Kind::Added => {
                if *kind == Kind::Removed { original_old += 1 } else { original_new += 1 }
                if !in_block {
                    in_block = true;
                    take = accepted.get(*index).copied().unwrap_or(false);
                    kept |= take;
                    *index += 1;
                }
                last_dropped = false;
                if take {
                    lines.push_str(line);
                    if *kind == Kind::Removed { old_count += 1 } else { new_count += 1 }
                } else if *kind == kept_side {
                    lines.push(' ');
                    lines.push_str(&line[1..]);
                    (old_count, new_count) = (old_count + 1, new_count + 1);
                } else {
                    last_dropped = true;
                }
            }
            Kind::Marker => {
                if !last_dropped {
                    lines.push_str(line);
                }
            }
        }
    }
    Reduced { lines, kept, old_count, new_count, original_old, original_new }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::apply::{ApplyOptions, apply};

    const DOC: &str = "one\ntwo\nthree\nfour\nfive\n";
    const THREE: &str = "--- a/f.md\n+++ b/f.md\n@@ -1,5 +1,5 @@\n-one\n+ONE\n two\n-three\n+THREE\n four\n-five\n+FIVE\n";

    fn applied(patch: &str, doc: &str, reverse: bool) -> String {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f.md"), doc).unwrap();
        let options = ApplyOptions { directory: Some(dir.path().into()), reverse, ..ApplyOptions::default() };
        apply(patch, "p", &options).unwrap();
        std::fs::read_to_string(dir.path().join("f.md")).unwrap()
    }

    #[test]
    fn finds_each_block_with_its_lines() {
        let b = blocks(THREE);
        assert_eq!(b.len(), 3);
        assert_eq!((b[1].old_start, b[1].removed.clone(), b[1].added.clone()), (3, vec!["three".into()], vec!["THREE".into()]));
        assert_eq!(b[2].file, "f.md");
        assert!(b.iter().all(|c| c.note.is_none() && (!c.removed.is_empty() || !c.added.is_empty())));
    }

    #[test]
    fn accepting_one_and_three_applies_only_those() {
        let reduced = reduce(THREE, &[true, false, true], false).unwrap();
        assert_eq!(applied(&reduced, DOC, false), "ONE\ntwo\nthree\nfour\nFIVE\n");
    }

    #[test]
    fn declining_everything_gives_nothing() {
        assert_eq!(reduce(THREE, &[false, false, false], false), None);
    }

    #[test]
    fn a_hunk_with_every_block_declined_is_dropped() {
        let two_hunks = "--- a/f.md\n+++ b/f.md\n@@ -1,2 +1,2 @@\n-one\n+ONE\n two\n@@ -5 +5,2 @@\n five\n+six\n";
        let reduced = reduce(two_hunks, &[false, true], false).unwrap();
        assert_eq!(reduced, "--- a/f.md\n+++ b/f.md\n@@ -5,1 +5,2 @@\n five\n+six\n");
        assert_eq!(applied(&reduced, DOC, false), "one\ntwo\nthree\nfour\nfive\nsix\n");
        let reduced = reduce(two_hunks, &[true, false], false).unwrap();
        assert_eq!(applied(&reduced, DOC, false), "ONE\ntwo\nthree\nfour\nfive\n");
    }

    #[test]
    fn later_hunks_start_where_earlier_accepted_ones_leave_them() {
        let patch = "--- a/f.md\n+++ b/f.md\n@@ -1 +1,2 @@\n one\n+one and a half\n@@ -4,2 +5,2 @@\n four\n-five\n+FIVE\n";
        let reduced = reduce(patch, &[true, true], false).unwrap();
        assert!(reduced.contains("@@ -4,2 +5,2 @@"), "{reduced}");
    }

    #[test]
    fn selection_works_in_reverse() {
        let all = applied(THREE, DOC, false);
        let reduced = reduce(THREE, &[false, true, false], true).unwrap();
        assert_eq!(applied(&reduced, &all, true), "ONE\ntwo\nthree\nfour\nFIVE\n");
        let two_hunks = "--- a/f.md\n+++ b/f.md\n@@ -1,2 +1,3 @@\n one\n+one b\n two\n@@ -4,2 +5,2 @@\n four\n-five\n+FIVE\n";
        let all = applied(two_hunks, DOC, false);
        let reduced = reduce(two_hunks, &[false, true], true).unwrap();
        assert_eq!(applied(&reduced, &all, true), "one\none b\ntwo\nthree\nfour\nfive\n");
    }

    #[test]
    fn notes_go_with_their_blocks_and_are_left_out_of_the_reduced_patch() {
        let patch = format!("copyholder review of f.md: m\n1. line 1, source b.md:1. Reason: a\n2. line 3, source b.md:2. Reason: b\n{THREE}");
        let b = blocks(&patch);
        assert!(b[0].note.as_deref().unwrap().starts_with("1."));
        assert!(b[1].note.as_deref().unwrap().starts_with("2."));
        assert!(b[2].note.as_deref().unwrap().starts_with("2."));
        assert!(reduce(&patch, &[true, true, true], false).unwrap().starts_with("--- a/f.md"));
    }

    #[test]
    fn a_missing_newline_marker_follows_its_line() {
        let patch = "--- a/f.md\n+++ b/f.md\n@@ -1,2 +1,2 @@\n one\n-two\n\\ No newline at end of file\n+TWO\n\\ No newline at end of file\n";
        let declined = reduce(patch, &[false], false);
        assert_eq!(declined, None);
        assert_eq!(applied(&reduce(patch, &[true], false).unwrap(), "one\ntwo", false), "one\nTWO");
    }

    #[test]
    fn several_files_keep_their_own_headers() {
        let patch = format!("{THREE}{}", THREE.replace("f.md", "g.md"));
        let b = blocks(&patch);
        assert_eq!(b.len(), 6);
        assert_eq!(b[3].file, "g.md");
        let reduced = reduce(&patch, &[false, false, false, true, false, false], false).unwrap();
        assert!(reduced.starts_with("--- a/g.md\n+++ b/g.md\n"), "{reduced}");
    }

    #[test]
    fn bank_notes_follow_their_file() {
        let patch = "copyholder bank of a/r.md: m\n\
            1. bank/bullets.markdown line 1: new, from document line 9. Reason: a\n\
            2. bank/profiles.markdown line 1: new, from document line 2. Reason: b\n\n\
            --- a/bank/bullets.markdown\n+++ b/bank/bullets.markdown\n@@ -1 +1,2 @@\n x\n+y\n\
            --- a/bank/profiles.markdown\n+++ b/bank/profiles.markdown\n@@ -1 +1,2 @@\n p\n+q\n";
        let b = blocks(patch);
        assert_eq!(b.len(), 2);
        assert!(b[0].note.as_deref().unwrap().starts_with("1."), "{b:?}");
        assert!(b[1].note.as_deref().unwrap().starts_with("2."), "{b:?}");
    }
}
