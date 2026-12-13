//! Inline text → boxes, glue and penalties (TeX's paragraph model).

use std::collections::HashSet;
use std::path::Path;

use super::faces::{self, Fonts};
use super::linebreak::{FIL, INFINITY, Item};
use super::shape::{self, Shaped};
use crate::document::Span;
use crate::error::Error;
use crate::template::schema::{Color, TextStyle};

/// TeX's `\hyphenpenalty` and `\exhyphenpenalty`.
const HYPHEN_PENALTY: i32 = 50;
/// FR-007b: words shorter than this are never hyphenated.
const MIN_WORD: usize = 6;
/// FR-007b: letters kept on each side of a hyphenation break.
const MIN_SIDE: usize = 3;

/// A shaped piece of a word in one style.
#[derive(Debug, Clone)]
pub struct Fragment {
    pub shaped: Shaped,
    pub color: Color,
    pub link: Option<String>,
    pub space: Shaped,
    pub hyphen: Shaped,
}

/// What an item draws.
#[derive(Debug, Clone, PartialEq)]
pub enum Payload {
    /// Glyphs `range` of fragment `frag`.
    Glyphs { frag: usize, range: std::ops::Range<usize> },
    /// An interword space drawn with fragment `frag`'s space glyph.
    Space { frag: usize },
    /// A hyphenation point; draws fragment `frag`'s hyphen if broken here.
    Hyphen { frag: usize },
    None,
}

/// A paragraph ready for line breaking.
#[derive(Debug, Clone, Default)]
pub struct Paragraph {
    pub items: Vec<Item>,
    pub payloads: Vec<Payload>,
    pub frags: Vec<Fragment>,
}

/// Everything needed to turn inline text into items.
pub struct TextContext<'a> {
    pub fonts: &'a Fonts,
    pub path: &'a Path,
    pub line: usize,
    pub link_color: Color,
    /// Lowercase words that must never be hyphenated (front matter keywords).
    pub keywords: &'a HashSet<String>,
}

impl TextContext<'_> {
    fn shape(&self, style: &TextStyle, text: &str) -> Result<Shaped, Error> {
        let face = faces::resolve(style).map_err(|m| Error::Unsupported {
            path: self.path.to_path_buf(),
            line: self.line,
            element: format!("text style here: {m}"),
        })?;
        shape::shape(self.fonts, face, style.size, text).map_err(|ch| Error::MissingGlyph {
            path: self.path.to_path_buf(),
            line: Some(self.line),
            ch,
            code: u32::from(ch),
        })
    }
}

struct Piece {
    text: String,
    style: TextStyle,
    color: Color,
    link: Option<String>,
}

/// Builds a paragraph from inline spans in `base` style. Hyphenation points
/// are added when `hyphenate` is set (FR-007b rules apply).
///
/// # Errors
/// A style with no font face, or a character the font cannot show.
pub fn build(ctx: &TextContext<'_>, spans: &[Span], base: &TextStyle, hyphenate: bool) -> Result<Paragraph, Error> {
    let mut p = Paragraph::default();
    let mut word: Vec<Piece> = Vec::new();
    let mut pending_space = false;
    for span in spans {
        let style = base.emphasized(span.bold, span.italic);
        let color = if span.link.is_some() { ctx.link_color } else { style.color };
        for (is_space, chunk) in split_spaces(&span.text) {
            if is_space {
                if !word.is_empty() {
                    p.push_word(ctx, std::mem::take(&mut word), hyphenate)?;
                    pending_space = true;
                }
            } else {
                if pending_space {
                    p.push_space();
                    pending_space = false;
                }
                word.push(Piece { text: chunk.to_string(), style: style.clone(), color, link: span.link.clone() });
            }
        }
    }
    if !word.is_empty() {
        p.push_word(ctx, word, hyphenate)?;
    }
    p.push(Item::penalty(0.0, INFINITY, false), Payload::None);
    p.push(Item::glue(0.0, FIL, 0.0), Payload::None);
    p.push(Item::penalty(0.0, -INFINITY, false), Payload::None);
    Ok(p)
}

fn split_spaces(text: &str) -> Vec<(bool, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_space: Option<bool> = None;
    for (i, c) in text.char_indices() {
        let s = c.is_whitespace() && c != '\u{a0}';
        if in_space.is_some_and(|prev| prev != s) {
            out.push((in_space.unwrap_or(false), &text[start..i]));
            start = i;
        }
        in_space = Some(s);
    }
    if let Some(s) = in_space {
        out.push((s, &text[start..]));
    }
    out
}

impl Paragraph {
    fn push(&mut self, item: Item, payload: Payload) {
        self.items.push(item);
        self.payloads.push(payload);
    }

    fn push_word(&mut self, ctx: &TextContext<'_>, pieces: Vec<Piece>, hyphenate: bool) -> Result<(), Error> {
        let single = pieces.len() == 1;
        for piece in pieces {
            let shaped = ctx.shape(&piece.style, &piece.text)?;
            let space = ctx.shape(&piece.style, " ")?;
            let hyphen = ctx.shape(&piece.style, "-")?;
            let frag = self.frags.len();
            let breaks = break_points(&piece.text, single && hyphenate, ctx.keywords);
            self.frags.push(Fragment { shaped, color: piece.color, link: piece.link, space, hyphen });
            let shaped = &self.frags[frag].shaped;
            let mut start = 0;
            let mut cuts: Vec<(usize, bool)> = Vec::new();
            for (offset, explicit) in breaks {
                if let Some(j) = shaped.glyphs.iter().position(|g| g.cluster == offset)
                    && j > start
                {
                    cuts.push((j, explicit));
                    start = j;
                }
            }
            let hyphen_width = self.frags[frag].hyphen.width();
            let mut from = 0;
            for (j, explicit) in cuts {
                let w = glyph_width(&self.frags[frag].shaped, from..j);
                self.push(Item::boxed(w), Payload::Glyphs { frag, range: from..j });
                if explicit {
                    self.push(Item::penalty(0.0, HYPHEN_PENALTY, true), Payload::None);
                } else {
                    self.push(Item::penalty(hyphen_width, HYPHEN_PENALTY, true), Payload::Hyphen { frag });
                }
                from = j;
            }
            let end = self.frags[frag].shaped.glyphs.len();
            let w = glyph_width(&self.frags[frag].shaped, from..end);
            self.push(Item::boxed(w), Payload::Glyphs { frag, range: from..end });
        }
        Ok(())
    }

    /// Interword glue after the last fragment, sized by TeX's space factor.
    fn push_space(&mut self) {
        let Some(frag) = self.frags.len().checked_sub(1) else { return };
        let w = self.frags[frag].space.width();
        let sf = space_factor(&self.frags[frag].shaped.text);
        let (stretch, shrink, extra) = (w / 2.0, w / 3.0, w / 3.0);
        let width = if sf >= 2000.0 { w + extra } else { w };
        self.push(Item::glue(width, stretch * sf / 1000.0, shrink * 1000.0 / sf), Payload::Space { frag });
    }
}

fn glyph_width(shaped: &Shaped, range: std::ops::Range<usize>) -> f32 {
    shaped.glyphs[range].iter().map(|g| g.advance).sum()
}

/// TeX's space factor after `text` (non-French spacing).
fn space_factor(text: &str) -> f32 {
    let mut chars = text.chars().rev().skip_while(|c| matches!(c, ')' | ']' | '"' | '\'' | '\u{201d}' | '\u{2019}'));
    let Some(last) = chars.next() else { return 1000.0 };
    let before_upper = chars.next().is_some_and(char::is_uppercase);
    match last {
        '.' | '?' | '!' => if before_upper { 1000.0 } else { 3000.0 },
        ':' => 2000.0,
        ';' => 1500.0,
        ',' => 1250.0,
        _ => 1000.0,
    }
}

/// Byte offsets where `word` may break: after explicit hyphens, and at
/// hyphenation points when allowed (FR-007b). `true` marks explicit hyphens.
fn break_points(word: &str, hyphenate: bool, keywords: &HashSet<String>) -> Vec<(usize, bool)> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = word.char_indices().collect();
    for w in chars.windows(3) {
        if w[1].1 == '-' && w[0].1.is_alphabetic() && w[2].1.is_alphabetic() {
            out.push((w[2].0, true));
        }
    }
    if hyphenate && !out.is_empty() {
        return out;
    }
    if !hyphenate {
        return out;
    }
    let start = word.find(char::is_alphabetic).unwrap_or(word.len());
    let core_len: usize = word[start..]
        .chars()
        .take_while(|c| c.is_alphabetic())
        .map(char::len_utf8)
        .sum();
    let core = &word[start..start + core_len];
    let letters = core.chars().count();
    let lower = core.to_lowercase();
    let forbidden = letters < MIN_WORD
        || core.chars().any(char::is_uppercase)
        || word.chars().any(|c| c.is_ascii_digit())
        || word.contains("://")
        || word.contains('@')
        || word.contains('/')
        || word.starts_with("www.")
        || keywords.contains(&lower);
    if forbidden {
        return out;
    }
    let mut offset = start;
    let mut seen = 0;
    let syllables: Vec<&str> = hypher::hyphenate(core, hypher::Lang::English).collect();
    for syl in &syllables[..syllables.len().saturating_sub(1)] {
        offset += syl.len();
        seen += syl.chars().count();
        if seen >= MIN_SIDE && letters - seen >= MIN_SIDE {
            out.push((offset, false));
        }
    }
    out
}

/// Lowercase words of the front matter keywords.
#[must_use]
pub fn keyword_words(keywords: &[String]) -> HashSet<String> {
    keywords
        .iter()
        .flat_map(|k| k.split_whitespace())
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .filter(|w| !w.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::linebreak::Kind;
    use crate::template::schema::{Family, Shape};

    fn style() -> TextStyle {
        TextStyle {
            family: Family::Serif,
            size: 9.96,
            bold: false,
            shape: Shape::Upright,
            small_caps: false,
            color: Color::BLACK,
            line_height: 1.2,
            space_before: 0.0,
            space_after: 0.0,
        }
    }

    fn span(text: &str) -> Span {
        Span { text: text.into(), bold: false, italic: false, link: None }
    }

    fn ctx<'a>(fonts: &'a Fonts, kw: &'a HashSet<String>) -> TextContext<'a> {
        TextContext { fonts, path: Path::new("t.md"), line: 7, link_color: Color { r: 0, g: 0, b: 255 }, keywords: kw }
    }

    #[test]
    fn space_factors_follow_tex() {
        assert!((space_factor("done.") - 3000.0).abs() < 1.0);
        assert!((space_factor("U.S.") - 1000.0).abs() < 1.0);
        assert!((space_factor("(end.)") - 3000.0).abs() < 1.0);
        assert!((space_factor("a,") - 1250.0).abs() < 1.0);
        assert!((space_factor("a:") - 2000.0).abs() < 1.0);
        assert!((space_factor("a;") - 1500.0).abs() < 1.0);
        assert!((space_factor("a") - 1000.0).abs() < 1.0);
    }

    #[test]
    fn hyphenation_rules() {
        let none = HashSet::new();
        let pts = break_points("performance,", true, &none);
        assert!(!pts.is_empty());
        for (o, explicit) in &pts {
            assert!(!explicit);
            assert!(*o >= 3 && *o <= "performance".len() - 3, "{pts:?}");
        }
        assert!(break_points("small", true, &none).is_empty(), "short word");
        assert!(break_points("Kubernetes", true, &none).is_empty(), "capital");
        assert!(break_points("version2beta", true, &none).is_empty(), "digit");
        assert!(break_points("example.com/foo", true, &none).is_empty(), "url");
        assert!(break_points("performance", false, &none).is_empty(), "disabled");
        let kw = keyword_words(&["Performance tuning".into()]);
        assert!(break_points("performance", true, &kw).is_empty(), "keyword");
        assert_eq!(break_points("co-wrote", true, &none), vec![(3, true)]);
        assert_eq!(break_points("co-wrote", false, &none), vec![(3, true)]);
    }

    #[test]
    fn paragraph_items_have_glue_and_end_with_forced_break() {
        let fonts = Fonts::load();
        let kw = HashSet::new();
        let p = build(&ctx(&fonts, &kw), &[span("Foo bar. Baz")], &style(), true).unwrap();
        let glue: Vec<f32> = p.items.iter().filter_map(|i| match i.kind {
            Kind::Glue { stretch, .. } if stretch < FIL => Some(i.width),
            _ => None,
        }).collect();
        assert_eq!(glue.len(), 2);
        assert!(glue[1] > glue[0], "sentence space is wider: {glue:?}");
        assert!(matches!(p.items.last().unwrap().kind, Kind::Penalty { penalty, .. } if penalty == -INFINITY));
        assert_eq!(p.items.len(), p.payloads.len());
    }

    #[test]
    fn styled_pieces_and_links() {
        let fonts = Fonts::load();
        let kw = HashSet::new();
        let spans = [
            Span { text: "see ".into(), bold: false, italic: false, link: None },
            Span { text: "quux".into(), bold: true, italic: false, link: Some("https://q".into()) },
            Span { text: ",".into(), bold: false, italic: false, link: None },
        ];
        let p = build(&ctx(&fonts, &kw), &spans, &style(), true).unwrap();
        assert_eq!(p.frags.len(), 3);
        assert_eq!(p.frags[1].color, Color { r: 0, g: 0, b: 255 });
        assert_eq!(p.frags[1].link.as_deref(), Some("https://q"));
        assert_ne!(p.frags[1].shaped.face, p.frags[0].shaped.face);
    }

    #[test]
    fn missing_glyph_names_line() {
        let fonts = Fonts::load();
        let kw = HashSet::new();
        let e = build(&ctx(&fonts, &kw), &[span("a \u{1F600}")], &style(), true).unwrap_err();
        assert!(e.to_string().contains("line 7"), "{e}");
    }

    #[test]
    fn hyphen_penalties_are_inserted() {
        let fonts = Fonts::load();
        let kw = HashSet::new();
        let p = build(&ctx(&fonts, &kw), &[span("performance")], &style(), true).unwrap();
        assert!(p.payloads.iter().any(|x| matches!(x, Payload::Hyphen { .. })));
        let p = build(&ctx(&fonts, &kw), &[span("performance")], &style(), false).unwrap();
        assert!(!p.payloads.iter().any(|x| matches!(x, Payload::Hyphen { .. })));
    }
}
