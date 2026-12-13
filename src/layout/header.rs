//! Header, running-header and closing rows (FR-005b): left/center/right
//! slots, spread rows, multi-line slots.

use std::collections::BTreeMap;

use super::faces::{self, Fonts};
use super::justify::{Line, Run};
use super::shape;
use crate::error::Error;
use crate::template::schema::{Row, RowCells, TemplateSettings};
use crate::template::slots::Slot;

/// One visual line of a row.
#[derive(Debug, Clone, PartialEq)]
pub struct RowLine {
    /// Extra space before this line (the row's `space_before`, first line only).
    pub space_before: f32,
    pub leading: f32,
    pub line: Line,
}

/// Inputs shared by every row of a template.
pub struct RowContext<'a> {
    pub fonts: &'a Fonts,
    pub template: &'a str,
    pub settings: &'a TemplateSettings,
    pub fields: &'a BTreeMap<String, String>,
    /// Per-field link targets from the front matter.
    pub urls: &'a BTreeMap<String, String>,
    /// Text width between the margins.
    pub width: f32,
}

struct SetSlot {
    lines: Vec<Line>,
    leading: f32,
}

impl RowContext<'_> {
    fn set_slot(&self, slot: &Slot, page: usize) -> Result<SetSlot, Error> {
        let style = self.settings.style(&slot.style);
        let face = faces::resolve(style).map_err(|m| Error::TemplateInvalid {
            template: self.template.into(),
            message: format!("style `{}`: {m}", slot.style),
        })?;
        let expanded = slot.expand(self.template, self.fields, self.urls, &self.settings.links, page)?;
        let mut lines = Vec::with_capacity(expanded.len());
        for pieces in expanded {
            let mut line = Line::default();
            let mut x = 0.0;
            for piece in pieces.into_iter().filter(|p| !p.text.is_empty()) {
                let shaped = shape::shape(self.fonts, face, style.size, &piece.text).map_err(|ch| {
                    Error::TemplateInvalid {
                        template: self.template.into(),
                        message: format!("the font for style `{}` cannot show {ch:?} in {:?}", slot.style, piece.text),
                    }
                })?;
                let color = if piece.link.is_some() { self.settings.link_color } else { style.color };
                line.height = line.height.max(shape::height(self.fonts, &shaped));
                let run = Run::from_shaped(&shaped, color, piece.link, x);
                x += run.width();
                line.runs.push(run);
            }
            lines.push(line);
        }
        Ok(SetSlot { lines, leading: style.leading() })
    }

    /// Sets one row into visual lines, positioned within the text width.
    ///
    /// # Errors
    /// A missing field, a face or glyph the style lacks, or overlapping slots.
    pub fn set_row(&self, row: &Row, place: &str, page: usize) -> Result<Vec<RowLine>, Error> {
        match &row.cells {
            RowCells::Spread(items) => {
                let set: Vec<SetSlot> = items.iter().map(|s| self.set_slot(s, page)).collect::<Result<_, _>>()?;
                let first: Vec<Line> = set.iter().map(|s| s.lines.first().cloned().unwrap_or_default()).collect();
                let total: f32 = first.iter().map(Line::width).sum();
                let gaps = f32_count(first.len().saturating_sub(1));
                let gap = if gaps > 0.0 { (self.width - total) / gaps } else { 0.0 };
                if gap < 0.0 {
                    return Err(self.overlap(place));
                }
                let mut line = Line::default();
                let mut x = 0.0;
                for l in first {
                    let w = l.width();
                    line.height = line.height.max(l.height);
                    line.runs.extend(shifted(l, x));
                    x += w + gap;
                }
                let leading = set.iter().map(|s| s.leading).fold(0.0, f32::max);
                Ok(vec![RowLine { space_before: row.space_before, leading, line }])
            }
            RowCells::Aligned { left, center, right } => {
                let set = |s: &Option<Slot>| s.as_ref().map(|s| self.set_slot(s, page)).transpose();
                let (left, center, right) = (set(left)?, set(center)?, set(right)?);
                let count = [&left, &center, &right].iter().filter_map(|s| s.as_ref().map(|s| s.lines.len())).max().unwrap_or(0);
                let mut out = Vec::with_capacity(count);
                for k in 0..count {
                    let get = |s: &Option<SetSlot>| s.as_ref().and_then(|s| s.lines.get(k).cloned().map(|l| (l, s.leading)));
                    let (left_line, center_line, right_line) = (get(&left), get(&center), get(&right));
                    let mut line = Line::default();
                    let mut leading: f32 = 0.0;
                    let mut spans: Vec<(f32, f32)> = Vec::new();
                    for (part, align) in [(left_line, 0), (center_line, 1), (right_line, 2)] {
                        let Some((part, lead)) = part else { continue };
                        let part_width = part.width();
                        let start = match align {
                            0 => 0.0,
                            1 => (self.width - part_width) / 2.0,
                            _ => self.width - part_width,
                        };
                        spans.push((start, start + part_width));
                        leading = leading.max(lead);
                        line.height = line.height.max(part.height);
                        line.runs.extend(shifted(part, start));
                    }
                    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
                    if spans.windows(2).any(|w| w[0].1 > w[1].0 + 0.01) {
                        return Err(self.overlap(place));
                    }
                    let space_before = if k == 0 { row.space_before } else { 0.0 };
                    out.push(RowLine { space_before, leading, line });
                }
                Ok(out)
            }
        }
    }

    fn overlap(&self, place: &str) -> Error {
        Error::SlotOverlap { template: self.template.into(), place: place.into() }
    }
}

fn shifted(line: Line, dx: f32) -> Vec<Run> {
    line.runs
        .into_iter()
        .map(|mut r| {
            r.x += dx;
            r
        })
        .collect()
}

fn f32_count(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::lookup::Locations;

    fn fields() -> BTreeMap<String, String> {
        [
            ("name", "Foo Bar"),
            ("title", "Baz Engineer"),
            ("city", "CITY"),
            ("state", "ST"),
            ("email", "first.last@example.com"),
            ("phone", "212-555-1212"),
            ("linkedin", "linkedin.com/in/foo-bar"),
            ("github", "github.com/foobar"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
    }

    #[test]
    fn farmer_resume_header_rows() {
        let fonts = Fonts::load();
        let t = Locations::default().load("farmer-resume").unwrap();
        let f = fields();
        let ctx = RowContext { fonts: &fonts, template: "farmer-resume", settings: &t.settings, fields: &f, urls: &BTreeMap::new(), width: 468.0 };
        let rows = &t.settings.first_page.header;
        let name = ctx.set_row(&rows[0], "row 1", 1).unwrap();
        let w = name[0].line.width() - name[0].line.runs[0].x;
        assert!((name[0].line.runs[0].x - (468.0 - w) / 2.0).abs() < 0.01, "centered");
        let title = ctx.set_row(&rows[1], "row 2", 1).unwrap();
        assert!((title[0].line.width() - 468.0).abs() < 0.01, "right slot ends at margin");
        assert!((title[0].space_before - 6.88).abs() < 1e-4);
        let spread = ctx.set_row(&rows[2], "row 3", 1).unwrap();
        assert!((spread[0].line.width() - 468.0).abs() < 0.01, "spread fills width");
        let links: Vec<_> = spread[0].line.runs.iter().filter_map(|r| r.link.clone()).collect();
        assert_eq!(links, ["mailto:first.last@example.com", "tel:212-555-1212", "https://linkedin.com/in/foo-bar", "https://github.com/foobar"]);
    }

    #[test]
    fn multiline_slot_and_page_number() {
        let fonts = Fonts::load();
        let t = Locations::default().load("farmer-cover").unwrap();
        let f = fields();
        let ctx = RowContext { fonts: &fonts, template: "farmer-cover", settings: &t.settings, fields: &f, urls: &BTreeMap::new(), width: 468.0 };
        let lines = ctx.set_row(&t.settings.first_page.header[1], "row 2", 1).unwrap();
        assert_eq!(lines.len(), 4);
        for l in &lines {
            assert!((l.line.width() - 468.0).abs() < 0.01, "right aligned");
        }
        let r = Locations::default().load("farmer-resume").unwrap();
        let ctx = RowContext { fonts: &fonts, template: "farmer-resume", settings: &r.settings, fields: &f, urls: &BTreeMap::new(), width: 468.0 };
        let rh = &r.settings.later_pages.as_ref().unwrap().running_header.as_ref().unwrap().row;
        let l = ctx.set_row(rh, "running header", 2).unwrap();
        assert!(l[0].line.text().ends_with('2'));
    }

    #[test]
    fn overlapping_slots_are_an_error() {
        let fonts = Fonts::load();
        let t = Locations::default().load("farmer-resume").unwrap();
        let mut f = fields();
        f.insert("title".into(), "Foo ".repeat(60));
        let ctx = RowContext { fonts: &fonts, template: "farmer-resume", settings: &t.settings, fields: &f, urls: &BTreeMap::new(), width: 468.0 };
        let e = ctx.set_row(&t.settings.first_page.header[1], "first_page.header row 2", 1).unwrap_err();
        assert!(matches!(e, Error::SlotOverlap { .. }), "{e}");
        f.insert("github".into(), "x".repeat(200));
        let ctx = RowContext { fonts: &fonts, template: "farmer-resume", settings: &t.settings, fields: &f, urls: &BTreeMap::new(), width: 468.0 };
        assert!(ctx.set_row(&t.settings.first_page.header[2], "row 3", 1).is_err());
    }
}
