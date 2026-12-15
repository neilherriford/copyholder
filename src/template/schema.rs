//! Template TOML schema (contracts/files.md "Template"; data-model.md
//! `TemplateSettings`, `TextStyle`, `PageSpec`, `Row`).

use std::collections::BTreeMap;

use serde::Deserialize;

use super::slots::{self, Slot};
use crate::error::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PageSize {
    Letter,
    A4,
}

impl PageSize {
    /// Width and height in points.
    #[must_use]
    pub fn dimensions(self) -> (f32, f32) {
        match self {
            Self::Letter => (612.0, 792.0),
            Self::A4 => (595.276, 841.89),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Family {
    #[default]
    Serif,
    Sans,
}

/// data-model.md `TextStyle.shape`: italic and slanted are exclusive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Upright,
    Italic,
    Slanted,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };

    fn parse(s: &str) -> Option<Self> {
        let hex = s.strip_prefix('#')?;
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        Some(Self { r: byte(0)?, g: byte(2)?, b: byte(4)? })
    }
}

/// A resolved text style (data-model.md `TextStyle`).
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub family: Family,
    pub size: f32,
    pub bold: bool,
    pub shape: Shape,
    pub small_caps: bool,
    pub color: Color,
    pub line_height: f32,
    pub space_before: f32,
    pub space_after: f32,
}

impl TextStyle {
    /// Baseline-to-baseline distance.
    #[must_use]
    pub fn leading(&self) -> f32 {
        self.size * self.line_height
    }

    /// The same style in bold, italic, or both (for inline emphasis).
    #[must_use]
    pub fn emphasized(&self, bold: bool, italic: bool) -> Self {
        let mut s = self.clone();
        s.bold |= bold;
        if italic {
            s.shape = match s.shape {
                Shape::Italic => Shape::Upright,
                Shape::Upright | Shape::Slanted => Shape::Italic,
            };
        }
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Margins {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

/// Which named style each markdown element uses.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Elements {
    pub h1: String,
    pub h2: String,
    pub h3: String,
    pub paragraph: String,
    pub bullet: String,
    pub table: String,
    pub table_first_column: String,
    pub table_header: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionOverride {
    pub heading: String,
    pub h1: Option<String>,
    pub h2: Option<String>,
    pub h3: Option<String>,
    pub paragraph: Option<String>,
    pub bullet: Option<String>,
    pub table: Option<String>,
    pub table_first_column: Option<String>,
    pub table_header: Option<String>,
}

/// A placement rule: the section under `heading` (or its `child`th subsection) must end on
/// `page` (specs/006-fit-page-limit data-model.md `KeepOnPage`). Only `fit` reads it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeepOnPage {
    pub heading: String,
    pub child: Option<usize>,
    pub page: usize,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bullets {
    #[serde(default = "default_glyph")]
    pub glyph: String,
    #[serde(default)]
    pub glyph_x: f32,
    #[serde(default = "default_indent")]
    pub text_indent: f32,
}

impl Default for Bullets {
    fn default() -> Self {
        Self { glyph: default_glyph(), glyph_x: 0.0, text_indent: default_indent() }
    }
}

fn default_glyph() -> String {
    "•".into()
}

fn default_indent() -> f32 {
    12.0
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableGeometry {
    #[serde(default)]
    pub first_column_x: f32,
    /// `None`: the widest first-column text plus 12 pt.
    pub second_column_x: Option<f32>,
}

/// A header row (data-model.md `Row`).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub space_before: f32,
    pub cells: RowCells,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RowCells {
    Aligned { left: Option<Slot>, center: Option<Slot>, right: Option<Slot> },
    Spread(Vec<Slot>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunningHeader {
    pub offset: f32,
    pub row: Row,
}

/// data-model.md `PageSpec`.
#[derive(Debug, Clone, PartialEq)]
pub struct FirstPage {
    pub margins: Margins,
    pub header_gap: f32,
    pub header: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LaterPages {
    pub margins: Margins,
    pub running_header: Option<RunningHeader>,
}

/// A fully resolved template (data-model.md `TemplateSettings`).
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateSettings {
    pub page_limit: Option<usize>,
    pub page_size: PageSize,
    pub top_skip: f32,
    pub link_color: Color,
    pub styles: BTreeMap<String, TextStyle>,
    pub elements: Elements,
    pub section_overrides: Vec<SectionOverride>,
    pub keep_on_page: Vec<KeepOnPage>,
    pub bullets: Bullets,
    pub table: TableGeometry,
    pub links: BTreeMap<String, String>,
    pub first_page: FirstPage,
    pub later_pages: Option<LaterPages>,
    pub closing: Vec<Row>,
}

impl TemplateSettings {
    /// Parses and validates a template. `name` is used in error messages.
    ///
    /// # Errors
    /// Invalid TOML, unknown keys, bad values, or a reference to an undefined style.
    pub fn parse(name: &str, text: &str) -> Result<Self, Error> {
        let invalid = |message: String| Error::TemplateInvalid { template: name.into(), message };
        let raw: RawTemplate = toml::from_str(text).map_err(|e| {
            let line = e.span().map_or(1, |s| text[..s.start].matches('\n').count() + 1);
            invalid(format!("line {line}: {}", e.message()))
        })?;
        raw.resolve(name)
    }

    /// The style named `name`.
    ///
    /// # Panics
    /// Never for names taken from a parsed template: every reference is
    /// checked in [`TemplateSettings::parse`].
    #[must_use]
    pub fn style(&self, name: &str) -> &TextStyle {
        &self.styles[name]
    }

    /// The style name for `element` inside the section stack `headings`
    /// (innermost last), honoring section overrides.
    #[must_use]
    pub fn element_style<'a>(&'a self, element: Element, headings: &[String]) -> &'a str {
        for o in self.section_overrides.iter().rev() {
            if headings.iter().any(|h| h.eq_ignore_ascii_case(o.heading.trim()))
                && let Some(s) = element.pick_override(o)
            {
                return s;
            }
        }
        element.pick(&self.elements)
    }

    /// Every `{field}` used by the template's slots.
    #[must_use]
    pub fn fields(&self) -> Vec<&str> {
        let mut rows: Vec<&Row> = self.first_page.header.iter().chain(&self.closing).collect();
        if let Some(rh) = self.later_pages.as_ref().and_then(|l| l.running_header.as_ref()) {
            rows.push(&rh.row);
        }
        let mut out: Vec<&str> = rows.iter().flat_map(|r| r.slots()).flat_map(Slot::fields).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

impl Row {
    #[must_use]
    pub fn slots(&self) -> Vec<&Slot> {
        match &self.cells {
            RowCells::Aligned { left, center, right } => {
                [left, center, right].into_iter().flatten().collect()
            }
            RowCells::Spread(items) => items.iter().collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    Heading(u8),
    Paragraph,
    Bullet,
    Table,
    TableFirstColumn,
    TableHeader,
}

impl Element {
    fn pick(self, e: &Elements) -> &str {
        match self {
            Self::Heading(1) => &e.h1,
            Self::Heading(2) => &e.h2,
            Self::Heading(_) => &e.h3,
            Self::Paragraph => &e.paragraph,
            Self::Bullet => &e.bullet,
            Self::Table => &e.table,
            Self::TableFirstColumn => &e.table_first_column,
            Self::TableHeader => &e.table_header,
        }
    }

    fn pick_override(self, o: &SectionOverride) -> Option<&str> {
        match self {
            Self::Heading(1) => o.h1.as_deref(),
            Self::Heading(2) => o.h2.as_deref(),
            Self::Heading(_) => o.h3.as_deref(),
            Self::Paragraph => o.paragraph.as_deref(),
            Self::Bullet => o.bullet.as_deref(),
            Self::Table => o.table.as_deref(),
            Self::TableFirstColumn => o.table_first_column.as_deref(),
            Self::TableHeader => o.table_header.as_deref(),
        }
    }
}

// ---- raw TOML structures -------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTemplate {
    page_limit: Option<usize>,
    page_size: PageSize,
    #[serde(default = "default_top_skip")]
    top_skip: f32,
    link_color: Option<String>,
    styles: BTreeMap<String, RawStyle>,
    elements: Elements,
    #[serde(default)]
    section_overrides: Vec<SectionOverride>,
    #[serde(default)]
    keep_on_page: Vec<KeepOnPage>,
    #[serde(default)]
    bullets: Bullets,
    #[serde(default)]
    table: TableGeometry,
    #[serde(default)]
    links: BTreeMap<String, String>,
    first_page: RawFirstPage,
    later_pages: Option<RawLaterPages>,
    #[serde(default)]
    closing: Vec<RawRow>,
}

fn default_top_skip() -> f32 {
    10.0
}

// The bools mirror the template's TOML keys one to one (contracts/files.md).
#[allow(clippy::struct_excessive_bools)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStyle {
    #[serde(default)]
    family: Family,
    size: f32,
    #[serde(default)]
    bold: bool,
    #[serde(default)]
    italic: bool,
    #[serde(default)]
    slanted: bool,
    #[serde(default)]
    small_caps: bool,
    color: Option<String>,
    line_height: Option<f32>,
    #[serde(default)]
    space_before: f32,
    #[serde(default)]
    space_after: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFirstPage {
    margins: Margins,
    #[serde(default)]
    header_gap: f32,
    #[serde(default)]
    header: Vec<RawRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLaterPages {
    margins: Margins,
    running_header: Option<RawRunning>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRunning {
    offset: f32,
    left: Option<RawSlot>,
    center: Option<RawSlot>,
    right: Option<RawSlot>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRow {
    #[serde(default)]
    space_before: f32,
    left: Option<RawSlot>,
    center: Option<RawSlot>,
    right: Option<RawSlot>,
    spread: Option<Vec<RawSlot>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSlot {
    text: String,
    style: String,
}

impl RawTemplate {
    fn resolve(self, name: &str) -> Result<TemplateSettings, Error> {
        let invalid = |message: String| Error::TemplateInvalid { template: name.into(), message };
        let mut styles = BTreeMap::new();
        for (key, raw) in self.styles {
            let style = raw.resolve().map_err(|m| invalid(format!("style `{key}`: {m}")))?;
            styles.insert(key, style);
        }
        let check = |style: &str, place: &str| {
            if styles.contains_key(style) {
                Ok(())
            } else {
                Err(invalid(format!("{place} uses style `{style}`, which is not defined in [styles]")))
            }
        };
        let e = &self.elements;
        for (place, s) in [
            ("elements.h1", &e.h1),
            ("elements.h2", &e.h2),
            ("elements.h3", &e.h3),
            ("elements.paragraph", &e.paragraph),
            ("elements.bullet", &e.bullet),
            ("elements.table", &e.table),
            ("elements.table_first_column", &e.table_first_column),
            ("elements.table_header", &e.table_header),
        ] {
            check(s, place)?;
        }
        for o in &self.section_overrides {
            for s in [&o.h1, &o.h2, &o.h3, &o.paragraph, &o.bullet, &o.table, &o.table_first_column, &o.table_header]
                .into_iter()
                .flatten()
            {
                check(s, &format!("section override `{}`", o.heading))?;
            }
        }
        let link_color = match &self.link_color {
            None => Color::BLACK,
            Some(c) => Color::parse(c).ok_or_else(|| invalid(format!("link_color `{c}` is not #rrggbb")))?,
        };
        if self.page_limit == Some(0) {
            return Err(invalid("page_limit must be at least 1".into()));
        }
        for k in &self.keep_on_page {
            if k.page == 0 || k.child == Some(0) {
                return Err(invalid(format!("keep_on_page `{}`: page and child must be at least 1", k.heading)));
            }
        }
        let rows = |raw: Vec<RawRow>, place: &str| -> Result<Vec<Row>, Error> {
            raw.into_iter()
                .enumerate()
                .map(|(i, r)| r.resolve(&format!("{place} row {}", i + 1), &check))
                .collect()
        };
        let header = rows(self.first_page.header, "first_page.header")?;
        let closing = rows(self.closing, "closing")?;
        let later_pages = match self.later_pages {
            None => None,
            Some(l) => {
                let running_header = match l.running_header {
                    None => None,
                    Some(rh) => {
                        let row = RawRow {
                            space_before: 0.0,
                            left: rh.left,
                            center: rh.center,
                            right: rh.right,
                            spread: None,
                        }
                        .resolve("later_pages.running_header", &check)?;
                        Some(RunningHeader { offset: rh.offset, row })
                    }
                };
                Some(LaterPages { margins: l.margins, running_header })
            }
        };
        Ok(TemplateSettings {
            page_limit: self.page_limit,
            page_size: self.page_size,
            top_skip: self.top_skip,
            link_color,
            styles,
            elements: self.elements,
            section_overrides: self.section_overrides,
            keep_on_page: self.keep_on_page,
            bullets: self.bullets,
            table: self.table,
            links: self.links,
            first_page: FirstPage { margins: self.first_page.margins, header_gap: self.first_page.header_gap, header },
            later_pages,
            closing,
        })
    }
}

impl RawStyle {
    fn resolve(self) -> Result<TextStyle, String> {
        if self.size <= 0.0 {
            return Err("size must be positive".into());
        }
        let shape = match (self.italic, self.slanted) {
            (true, true) => return Err("`italic` and `slanted` cannot both be set".into()),
            (true, false) => Shape::Italic,
            (false, true) => Shape::Slanted,
            (false, false) => Shape::Upright,
        };
        let color = match &self.color {
            None => Color::BLACK,
            Some(c) => Color::parse(c).ok_or_else(|| format!("color `{c}` is not #rrggbb"))?,
        };
        Ok(TextStyle {
            family: self.family,
            size: self.size,
            bold: self.bold,
            shape,
            small_caps: self.small_caps,
            color,
            line_height: self.line_height.unwrap_or(1.2),
            space_before: self.space_before,
            space_after: self.space_after,
        })
    }
}

impl RawRow {
    fn resolve(self, place: &str, check: &dyn Fn(&str, &str) -> Result<(), Error>) -> Result<Row, Error> {
        let slot = |raw: RawSlot| -> Result<Slot, Error> {
            check(&raw.style, place)?;
            Ok(slots::parse(&raw.text, raw.style))
        };
        let aligned = self.left.is_some() || self.center.is_some() || self.right.is_some();
        let cells = match (self.spread, aligned) {
            (Some(_), true) => {
                return Err(Error::TemplateInvalid {
                    template: String::new(),
                    message: format!("{place}: use either `spread` or left/center/right, not both"),
                });
            }
            (Some(items), false) => RowCells::Spread(items.into_iter().map(slot).collect::<Result<_, _>>()?),
            (None, _) => RowCells::Aligned {
                left: self.left.map(slot).transpose()?,
                center: self.center.map(slot).transpose()?,
                right: self.right.map(slot).transpose()?,
            },
        };
        Ok(Row { space_before: self.space_before, cells })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"
page_size = "letter"
[styles]
body = { size = 10 }
[elements]
h1 = "body"
h2 = "body"
h3 = "body"
paragraph = "body"
bullet = "body"
table = "body"
table_first_column = "body"
table_header = "body"
[first_page]
margins = { top = 72, bottom = 72, left = 72, right = 72 }
"#;

    #[test]
    fn minimal_template_uses_defaults() {
        let t = TemplateSettings::parse("m", MINIMAL).unwrap();
        assert_eq!(t.page_limit, None);
        assert!((t.top_skip - 10.0).abs() < f32::EPSILON);
        assert_eq!(t.link_color, Color::BLACK);
        assert_eq!(t.bullets, Bullets::default());
        let body = t.style("body");
        assert!((body.leading() - 12.0).abs() < 1e-4);
        assert_eq!(body.shape, Shape::Upright);
        assert!(t.later_pages.is_none());
        assert!(t.fields().is_empty());
        assert!((PageSize::A4.dimensions().0 - 595.276).abs() < 0.01);
    }

    #[test]
    fn unknown_keys_are_rejected_with_line() {
        let e = TemplateSettings::parse("m", &format!("{MINIMAL}\nbogus = 1\n")).unwrap_err();
        assert!(e.to_string().contains("bogus"), "{e}");
        assert!(e.to_string().contains("line "), "{e}");
    }

    #[test]
    fn undefined_style_reference_is_rejected() {
        let t = MINIMAL.replace("h2 = \"body\"", "h2 = \"entry\"");
        let e = TemplateSettings::parse("m", &t).unwrap_err();
        assert!(e.to_string().contains("`entry`"), "{e}");
    }

    #[test]
    fn style_validation() {
        for (style, needle) in [
            ("{ size = 10, italic = true, slanted = true }", "cannot both"),
            ("{ size = 0 }", "positive"),
            ("{ size = 10, color = \"blue\" }", "#rrggbb"),
        ] {
            let t = MINIMAL.replace("body = { size = 10 }", &format!("body = {style}"));
            let e = TemplateSettings::parse("m", &t).unwrap_err();
            assert!(e.to_string().contains(needle), "{e}");
        }
        let t = format!("link_color = \"#00f\"\n{MINIMAL}");
        assert!(TemplateSettings::parse("m", &t).is_err());
        let t = format!("page_limit = 0\n{MINIMAL}");
        assert!(TemplateSettings::parse("m", &t).unwrap_err().to_string().contains("at least 1"));
    }

    #[test]
    fn keep_on_page_rules() {
        assert!(TemplateSettings::parse("m", MINIMAL).unwrap().keep_on_page.is_empty());
        let t = format!("{MINIMAL}[[keep_on_page]]\nheading = \"Experience\"\nchild = 1\npage = 1\n[[keep_on_page]]\nheading = \"Projects\"\npage = 2\n");
        let t = TemplateSettings::parse("m", &t).unwrap();
        assert_eq!(t.keep_on_page, [
            KeepOnPage { heading: "Experience".into(), child: Some(1), page: 1 },
            KeepOnPage { heading: "Projects".into(), child: None, page: 2 },
        ]);
        for bad in ["page = 0", "child = 0\npage = 1"] {
            let t = format!("{MINIMAL}[[keep_on_page]]\nheading = \"X\"\n{bad}\n");
            let e = TemplateSettings::parse("m", &t).unwrap_err();
            assert!(e.to_string().contains("at least 1"), "{e}");
            assert!(!e.help().is_empty());
        }
        let t = format!("{MINIMAL}[[keep_on_page]]\nheading = \"X\"\npage = 1\nbogus = 2\n");
        assert!(TemplateSettings::parse("m", &t).is_err());
    }

    #[test]
    fn emphasis_toggles_italic_and_adds_bold() {
        let t = TemplateSettings::parse("m", MINIMAL).unwrap();
        let s = t.style("body").emphasized(true, true);
        assert!(s.bold);
        assert_eq!(s.shape, Shape::Italic);
        assert_eq!(s.emphasized(false, true).shape, Shape::Upright);
    }

    #[test]
    fn section_overrides_apply_inside_matching_section() {
        let t = MINIMAL.replace("[styles]\nbody = { size = 10 }", "[styles]\nbody = { size = 10 }\nproject = { size = 10, bold = true }")
            + "[[section_overrides]]\nheading = \"Projects\"\nh2 = \"project\"\n";
        let t = TemplateSettings::parse("m", &t).unwrap();
        assert_eq!(t.element_style(Element::Heading(2), &["projects".into()]), "project");
        assert_eq!(t.element_style(Element::Heading(2), &["Experience".into()]), "body");
        assert_eq!(t.element_style(Element::Paragraph, &["Projects".into()]), "body");
    }

    #[test]
    fn rows_spread_running_header_and_fields() {
        let t = format!(
            "{MINIMAL}\n[[first_page.header]]\nspace_before = 2\nspread = [{{ text = \"{{email}}\", style = \"body\" }}, {{ text = \"|\", style = \"body\" }}]\n\
             [later_pages]\nmargins = {{ top = 72, bottom = 72, left = 72, right = 72 }}\n\
             [later_pages.running_header]\noffset = 47\nleft = {{ text = \"{{name}}\", style = \"body\" }}\nright = {{ text = \"{{page}}\", style = \"body\" }}\n"
        );
        let t = TemplateSettings::parse("m", &t).unwrap();
        assert!(matches!(t.first_page.header[0].cells, RowCells::Spread(ref v) if v.len() == 2));
        assert_eq!(t.later_pages.as_ref().unwrap().running_header.as_ref().unwrap().row.slots().len(), 2);
        assert_eq!(t.fields(), ["email", "name"]);
    }

    #[test]
    fn spread_and_aligned_are_exclusive() {
        let t = format!(
            "{MINIMAL}\n[[first_page.header]]\nleft = {{ text = \"a\", style = \"body\" }}\nspread = [{{ text = \"b\", style = \"body\" }}]\n"
        );
        let e = TemplateSettings::parse("m", &t).unwrap_err();
        assert!(e.to_string().contains("not both"), "{e}");
    }
}
