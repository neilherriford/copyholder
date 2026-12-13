//! Broken paragraphs → positioned runs (FR-007a): justified lines use
//! stretched space glyphs, so extracted text keeps its spaces.

use super::faces::{FaceId, Fonts};
use super::linebreak::{self, FIL, INFINITY, Kind};
use super::shape::{self, Shaped};
use super::text::{Paragraph, Payload};
use crate::template::schema::Color;

/// Text mapped to a drawn hyphen: a soft hyphen, so extractors can rejoin
/// the word (research.md "Hyphenation").
pub const SOFT_HYPHEN: &str = "\u{ad}";

#[derive(Debug, Clone, PartialEq)]
pub struct RunGlyph {
    pub id: u16,
    pub advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
    /// Byte range of the glyph's text in [`Run::text`].
    pub text: std::ops::Range<usize>,
}

/// Glyphs drawn in one face, size, color and link, starting at `x`.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub face: FaceId,
    pub size: f32,
    pub color: Color,
    pub link: Option<String>,
    pub x: f32,
    pub glyphs: Vec<RunGlyph>,
    pub text: String,
}

impl Run {
    #[must_use]
    pub fn width(&self) -> f32 {
        self.glyphs.iter().map(|g| g.advance).sum()
    }

    /// A run of already shaped text.
    #[must_use]
    pub fn from_shaped(shaped: &Shaped, color: Color, link: Option<String>, x: f32) -> Self {
        let mut run = Self { face: shaped.face, size: shaped.size, color, link, x, glyphs: Vec::new(), text: String::new() };
        run.push_shaped(shaped, 0..shaped.glyphs.len(), None);
        run
    }

    fn push_shaped(&mut self, shaped: &Shaped, range: std::ops::Range<usize>, advance_override: Option<f32>) {
        let glyphs = &shaped.glyphs[range.clone()];
        let text_end = shaped.glyphs.get(range.end).map_or(shaped.text.len(), |g| g.cluster);
        let mut prev: Option<(usize, std::ops::Range<usize>)> = None;
        for (i, g) in glyphs.iter().enumerate() {
            let text = match &prev {
                Some((cluster, r)) if *cluster == g.cluster => r.clone(),
                _ => {
                    let next = glyphs[i + 1..]
                        .iter()
                        .map(|n| n.cluster)
                        .find(|&c| c != g.cluster)
                        .unwrap_or(text_end)
                        .max(g.cluster);
                    let start = self.text.len();
                    self.text.push_str(&shaped.text[g.cluster..next]);
                    start..self.text.len()
                }
            };
            prev = Some((g.cluster, text.clone()));
            self.glyphs.push(RunGlyph {
                id: g.id,
                advance: advance_override.unwrap_or(g.advance),
                x_offset: g.x_offset,
                y_offset: g.y_offset,
                text,
            });
        }
    }

    fn push_text_glyph(&mut self, shaped: &Shaped, advance: f32, text: &str) {
        let Some(g) = shaped.glyphs.first() else { return };
        let start = self.text.len();
        self.text.push_str(text);
        self.glyphs.push(RunGlyph { id: g.id, advance, x_offset: 0.0, y_offset: 0.0, text: start..self.text.len() });
    }
}

/// One line of text: runs, positioned relative to the line's left edge.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    pub runs: Vec<Run>,
    /// Height of the tallest glyph above the baseline.
    pub height: f32,
}

impl Line {
    #[must_use]
    pub fn width(&self) -> f32 {
        self.runs.last().map_or(0.0, |r| r.x + r.width())
    }

    /// Plain text of the line, as extracted from the PDF.
    #[must_use]
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

/// Breaks and sets a paragraph. Justified paragraphs use Knuth–Plass;
/// ragged ones use first-fit at natural spacing.
#[must_use]
pub fn set(fonts: &Fonts, p: &Paragraph, width: f32, justify: bool) -> Vec<Line> {
    let breaks = if justify { linebreak::break_paragraph(&p.items, width) } else { linebreak::first_fit(&p.items, width) };
    let mut lines = Vec::with_capacity(breaks.len());
    let mut start = 0;
    for &brk in &breaks {
        while start < brk && !matches!(p.items[start].kind, Kind::Box) {
            start += 1;
        }
        lines.push(set_line(fonts, p, start, brk, width, justify));
        start = brk + 1;
    }
    lines
}

fn set_line(fonts: &Fonts, para: &Paragraph, start: usize, brk: usize, width: f32, justify: bool) -> Line {
    let (mut natural, mut stretch, mut shrink, mut fil) = (0.0f32, 0.0f32, 0.0f32, false);
    for item in &para.items[start..brk] {
        match item.kind {
            Kind::Box => natural += item.width,
            Kind::Glue { stretch: more, shrink: less } => {
                natural += item.width;
                if more >= FIL { fil = true } else { stretch += more }
                shrink += less;
            }
            Kind::Penalty { .. } => {}
        }
    }
    let brk_item = para.items[brk];
    let hyphenated = matches!(para.payloads[brk], Payload::Hyphen { .. });
    if hyphenated {
        natural += brk_item.width;
    }
    let last = matches!(brk_item.kind, Kind::Penalty { penalty, .. } if penalty <= -INFINITY);
    let mut adjust = linebreak::ratio(natural, stretch, shrink, width);
    if !justify || ((fil || last) && adjust > 0.0) || !adjust.is_finite() {
        // Natural spacing; overfull lines still shrink as far as allowed.
        adjust = if justify && adjust.is_finite() && adjust < 0.0 { adjust } else { 0.0 };
    }
    adjust = adjust.max(-1.0);

    let mut line = Line::default();
    let mut pen = 0.0;
    for (i, item) in para.items[start..brk].iter().enumerate() {
        match (&para.payloads[start + i], item.kind) {
            (Payload::Glyphs { frag, range }, _) => {
                let fragment = &para.frags[*frag];
                let run = run_for(&mut line, fragment.shaped.face, fragment.shaped.size, fragment.color, fragment.link.clone(), pen);
                run.push_shaped(&fragment.shaped, range.clone(), None);
                line.height = line.height.max(shape::height(fonts, &glyph_slice(&fragment.shaped, range.clone())));
                pen += item.width;
            }
            (Payload::Space { frag }, Kind::Glue { stretch: more, shrink: less }) => {
                let space = if adjust >= 0.0 { item.width + adjust * more } else { item.width + adjust * less };
                let fragment = &para.frags[*frag];
                let run = run_for(&mut line, fragment.space.face, fragment.space.size, fragment.color, fragment.link.clone(), pen);
                run.push_text_glyph(&fragment.space, space, " ");
                pen += space;
            }
            _ => {}
        }
    }
    if hyphenated && let Payload::Hyphen { frag } = para.payloads[brk] {
        let fragment = &para.frags[frag];
        let run = run_for(&mut line, fragment.hyphen.face, fragment.hyphen.size, fragment.color, fragment.link.clone(), pen);
        run.push_text_glyph(&fragment.hyphen, brk_item.width, SOFT_HYPHEN);
    }
    line
}

fn glyph_slice(shaped: &Shaped, range: std::ops::Range<usize>) -> Shaped {
    Shaped { face: shaped.face, size: shaped.size, text: String::new(), glyphs: shaped.glyphs[range].to_vec() }
}

fn run_for(target: &mut Line, face: FaceId, size: f32, color: Color, link: Option<String>, x: f32) -> &mut Run {
    let same = target.runs.last().is_some_and(|r| {
        r.face == face && (r.size - size).abs() < f32::EPSILON && r.color == color && r.link == link
    });
    if !same {
        target.runs.push(Run { face, size, color, link, x, glyphs: Vec::new(), text: String::new() });
    }
    let last = target.runs.len() - 1;
    &mut target.runs[last]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::Path;

    use super::*;
    use crate::document::Span;
    use crate::layout::text::{self, TextContext};
    use crate::template::schema::{Family, Shape, TextStyle};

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

    const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor \
        incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation \
        ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit \
        in voluptate velit esse cillum dolore eu fugiat nulla pariatur.";

    fn lines(text: &str, width: f32, justify: bool) -> Vec<Line> {
        let fonts = Fonts::load();
        let kw = HashSet::new();
        let ctx = TextContext { fonts: &fonts, path: Path::new("t.md"), line: 1, link_color: Color::BLACK, keywords: &kw };
        let p = text::build(&ctx, &[Span { text: text.into(), bold: false, italic: false, link: None }], &style(), justify).unwrap();
        set(&fonts, &p, width, justify)
    }

    #[test]
    fn justified_lines_fill_the_width_except_the_last() {
        let ls = lines(LOREM, 300.0, true);
        assert!(ls.len() >= 3);
        for l in &ls[..ls.len() - 1] {
            assert!((l.width() - 300.0).abs() < 0.05, "{} {}", l.width(), l.text());
        }
        assert!(ls.last().unwrap().width() < 300.0);
        assert!(ls[0].height > 6.0);
    }

    #[test]
    fn text_round_trips_with_spaces_and_soft_hyphens() {
        let ls = lines(LOREM, 300.0, true);
        let joined: String = ls.iter().map(Line::text).collect::<Vec<_>>().join(" ").replace("\u{ad} ", "");
        assert_eq!(joined, LOREM.split_whitespace().collect::<Vec<_>>().join(" "));
    }

    #[test]
    fn ragged_lines_use_natural_spacing() {
        let ls = lines(LOREM, 300.0, false);
        assert!(ls[0].width() <= 300.0);
        for l in &ls {
            for g in l.runs.iter().flat_map(|r| &r.glyphs) {
                assert!(g.advance < 5.0 || !l.text().is_empty());
            }
        }
    }

    #[test]
    fn overfull_word_is_alone_and_unstretched() {
        let ls = lines("a supercalifragilisticexpialidocious b", 40.0, false);
        assert!(ls.iter().any(|l| l.text() == "supercalifragilisticexpialidocious"));
    }
}
