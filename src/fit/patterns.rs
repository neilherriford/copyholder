//! Shortening patterns from the bank (specs/006-fit-page-limit research R4): a `Shortening
//! patterns` heading followed by a table of long wording, short wording and lines saved.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// data-model.md `Pattern`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub long: String,
    pub short: String,
    pub saved: Option<String>,
    pub file: PathBuf,
}

const HEADING: &str = "shortening patterns";

fn cells(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    t.split('|').map(|c| c.trim().to_string()).collect()
}

fn separator(cells: &[String]) -> bool {
    cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

/// The patterns in one bank file. The table's header row (the row above the `---` row) is
/// skipped, as are rows with an empty long or short cell.
#[must_use]
pub fn parse(file: &Path, text: &str) -> Vec<Pattern> {
    let mut out = Vec::new();
    let mut inside = false;
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut flush = |rows: &mut Vec<Vec<String>>| {
        let header = rows.iter().position(|r| separator(r)).map_or(0, |i| i + 1);
        for r in rows.drain(..).skip(header) {
            let (Some(long), Some(short)) = (r.first(), r.get(1)) else { continue };
            if long.is_empty() || short.is_empty() || separator(&r) {
                continue;
            }
            let saved = r.get(2).filter(|s| !s.is_empty()).cloned();
            out.push(Pattern { long: long.clone(), short: short.clone(), saved, file: file.to_path_buf() });
        }
    };
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            flush(&mut rows);
            inside = t.trim_start_matches('#').trim().eq_ignore_ascii_case(HEADING);
        } else if inside && t.starts_with('|') {
            rows.push(cells(t));
        }
    }
    flush(&mut rows);
    out
}

/// The patterns as sent after the instructions, or nothing when there are none.
#[must_use]
pub fn render(patterns: &[Pattern]) -> String {
    if patterns.is_empty() {
        return String::new();
    }
    let mut out = String::from("\n\nSHORTENING PATTERNS (long wording → short wording):\n");
    for p in patterns {
        let _ = write!(out, "- \"{}\" → \"{}\"", p.long, p.short);
        if let Some(s) = &p.saved {
            let _ = write!(out, " (saves {s})");
        }
        out.push('\n');
    }
    out
}

/// How many files the patterns come from.
#[must_use]
pub fn files(patterns: &[Pattern]) -> usize {
    let mut f: Vec<&Path> = patterns.iter().map(|p| p.file.as_path()).collect();
    f.dedup();
    f.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pat(long: &str, short: &str, saved: Option<&str>) -> Pattern {
        Pattern { long: long.into(), short: short.into(), saved: saved.map(Into::into), file: "bank/bullets.markdown".into() }
    }

    #[test]
    fn three_and_two_column_tables() {
        let text = "# Bullets\n\n- Foo.\n\n## Shortening patterns\n\n| Long | Short | Saves |\n|---|---|---|\n| in order to | to | 1 line |\n| utilized | used | |\n\n## NEVER USE\n\n| a | b |\n|---|---|\n| x | y |\n";
        assert_eq!(parse(Path::new("bank/bullets.markdown"), text), [pat("in order to", "to", Some("1 line")), pat("utilized", "used", None)]);
        let two = "### SHORTENING PATTERNS\n| long | short |\n| :-- | --: |\n| for example | e.g. |\n";
        assert_eq!(parse(Path::new("bank/bullets.markdown"), two), [pat("for example", "e.g.", None)]);
    }

    #[test]
    fn empty_cells_and_missing_sections_give_nothing() {
        let text = "## Shortening patterns\n\n| Long | Short |\n|---|---|\n| | to |\n| in order to | |\n";
        assert!(parse(Path::new("b.markdown"), text).is_empty());
        assert!(parse(Path::new("b.markdown"), "# Bullets\n\n| in order to | to |\n").is_empty());
        assert_eq!(render(&[]), "");
    }

    #[test]
    fn rendered_and_counted() {
        let mut other = pat("utilize", "use", None);
        other.file = "bank/profiles.markdown".into();
        let ps = [pat("in order to", "to", Some("1")), pat("a", "b", None), other];
        let r = render(&ps);
        assert!(r.contains("- \"in order to\" → \"to\" (saves 1)\n- \"a\" → \"b\"\n"), "{r}");
        assert_eq!(files(&ps), 2);
    }
}
