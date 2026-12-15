//! Vertical layout and pagination (FR-006, FR-009; contracts/files.md
//! "Vertical spacing"; data-model.md `Section`, `PageSpec.margins`,
//! `PageSpec.header_gap`, `Layout.overflow_lines`).

use std::collections::BTreeMap;
use std::path::Path;

use super::faces::{self, Fonts};
use super::header::{RowContext, RowLine};
use super::justify::{self, Line, Run};
use super::shape;
use super::text::{self, TextContext};
use crate::document::{Block, BlockKind, Document, Inline};
use crate::error::{Error, Warning};
use crate::template::Template;
use crate::template::schema::{Element, Margins, Row, TextStyle};

/// What a placed line is, for tests and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    Header,
    Running,
    Heading(u8),
    Paragraph,
    Bullet,
    Table,
    Closing,
}

/// Where a placed line came from: the 1-based document line of its heading, paragraph or
/// bullet item, and whether it is that item's last line (specs/006-fit-page-limit
/// data-model.md `Origin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub line: usize,
    pub last: bool,
}

/// A line placed on a page. `baseline` is measured from the page's top edge;
/// `x` is the left margin, and run positions are relative to it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLine {
    pub kind: LineKind,
    pub style: String,
    pub x: f32,
    pub baseline: f32,
    pub line: Line,
    /// `None` for the header, running header, closing and table lines.
    pub origin: Option<Origin>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    pub lines: Vec<PlacedLine>,
}

/// A laid-out document (data-model.md `Layout`).
#[derive(Debug, Clone)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub pages: Vec<Page>,
    /// Body lines beyond the page limit, if any.
    pub overflow_lines: Option<usize>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone)]
struct VLine {
    line: Line,
    leading: f32,
    space_before: f32,
    kind: LineKind,
    style: String,
    origin: Option<Origin>,
}

#[derive(Debug, Clone)]
struct VBlock {
    heading: bool,
    space_before: f32,
    space_after: f32,
    lines: Vec<VLine>,
}

#[derive(Debug, Clone)]
struct Unit {
    blocks: Vec<VBlock>,
    /// A section, kept on one page when it fits (FR-006).
    keep: bool,
    line: usize,
}

/// Lays out a document with a template.
///
/// # Errors
/// Template faces or fields the document cannot satisfy, missing glyphs, or
/// overlapping header slots.
pub fn layout(doc: &Document, template: &Template, fonts: &Fonts) -> Result<Layout, Error> {
    let s = &template.settings;
    let invalid = |message: String| Error::TemplateInvalid { template: template.name.clone(), message };
    for (name, style) in &s.styles {
        faces::resolve(style).map_err(|m| invalid(format!("style `{name}`: {m}")))?;
    }
    let (page_w, page_h) = s.page_size.dimensions();
    let first = s.first_page.margins;
    let later = s.later_pages.as_ref().map_or(first, |l| l.margins);
    if (first.left - later.left).abs() > 0.01 || (first.right - later.right).abs() > 0.01 {
        return Err(invalid("first_page and later_pages must have the same left and right margins".into()));
    }
    let width = page_w - first.left - first.right;
    let empty = BTreeMap::new();
    let fields = doc.front.as_ref().map_or(&empty, |f| &f.fields);
    let urls = doc.front.as_ref().map_or(&empty, |f| &f.urls);
    let keywords = text::keyword_words(doc.keywords());
    let rows = RowContext { fonts, template: &template.name, settings: s, fields, urls, width };

    let builder = BlockBuilder { fonts, template, width, keywords: &keywords, path: &doc.path };
    let blocks = builder.blocks(&doc.blocks)?;
    let units = group(blocks);

    let header = row_block(&rows, &s.first_page.header, "first_page.header", &LineKind::Header)?;
    let closing = row_block(&rows, &s.closing, "closing", &LineKind::Closing)?;
    let geometry = Geometry { page_h, first, later, top_skip: s.top_skip, header_gap: s.first_page.header_gap };
    let mut placer = place(&geometry, &header, &units, &closing, true);
    if let Some(rh) = s.later_pages.as_ref().and_then(|l| l.running_header.as_ref()) {
        for (i, page) in placer.pages.iter_mut().enumerate().skip(1) {
            let lines = rows.set_row(&rh.row, "later_pages.running_header", i + 1)?;
            let mut baseline = rh.offset;
            for (k, rl) in lines.into_iter().enumerate() {
                if k > 0 {
                    baseline += rl.space_before + rl.leading;
                }
                page.lines.push(PlacedLine { kind: LineKind::Running, style: String::new(), x: later.left, baseline, line: rl.line, origin: None });
            }
        }
    }

    // Lines over the limit: with sections allowed to split, so the count is
    // how many lines must go, not how many a moved section carried along.
    let overflow_lines = s.page_limit.filter(|&limit| placer.pages.len() > limit).map(|limit| {
        let flowed = place(&geometry, &header, &units, &closing, false);
        let over: usize = flowed.pages.iter().skip(limit).map(|p| p.lines.len()).sum();
        over.max(1)
    });
    Ok(Layout { width: page_w, height: page_h, pages: placer.pages, overflow_lines, warnings: placer.warnings })
}

#[derive(Clone, Copy)]
struct Geometry {
    page_h: f32,
    first: Margins,
    later: Margins,
    top_skip: f32,
    header_gap: f32,
}

/// Places the header, body units and closing. With `keep` false, sections
/// flow freely across pages.
fn place(g: &Geometry, header: &VBlock, units: &[Unit], closing: &VBlock, keep: bool) -> Placer {
    let mut placer = Placer {
        pages: vec![Page::default()],
        page: 0,
        baseline: 0.0,
        at_top: true,
        drop_space: true,
        prev_after: 0.0,
        prev_heading: false,
        page_h: g.page_h,
        first: g.first,
        later: g.later,
        top_skip: g.top_skip,
        warnings: Vec::new(),
    };
    if !header.lines.is_empty() {
        placer.place_lines(header);
        placer.prev_after = g.header_gap;
        placer.drop_space = true;
    }
    for unit in units {
        if keep {
            placer.place_unit(unit);
        } else {
            for block in &unit.blocks {
                placer.place_lines(block);
            }
        }
    }
    if !closing.lines.is_empty() {
        placer.place_unit(&Unit { blocks: vec![closing.clone()], keep, line: 0 });
    }
    placer
}

fn row_block(rows: &RowContext<'_>, list: &[Row], place: &str, kind: &LineKind) -> Result<VBlock, Error> {
    let mut lines = Vec::new();
    for (i, row) in list.iter().enumerate() {
        for RowLine { space_before, leading, line } in rows.set_row(row, &format!("{place} row {}", i + 1), 1)? {
            lines.push(VLine { line, leading, space_before, kind: kind.clone(), style: String::new(), origin: None });
        }
    }
    Ok(VBlock { heading: false, space_before: 0.0, space_after: 0.0, lines })
}

/// Groups blocks into units: content before the first heading is placed
/// freely; each section is kept together, and a section that is only a
/// heading is glued to the next one.
fn group(blocks: Vec<(VBlock, usize)>) -> Vec<Unit> {
    let mut sections: Vec<Unit> = Vec::new();
    for (block, line) in blocks {
        if block.heading {
            sections.push(Unit { blocks: vec![block], keep: true, line });
        } else if let Some(last) = sections.last_mut().filter(|u| u.keep) {
            last.blocks.push(block);
        } else {
            sections.push(Unit { blocks: vec![block], keep: false, line });
        }
    }
    let mut units: Vec<Unit> = Vec::new();
    let mut carry: Option<Unit> = None;
    let count = sections.len();
    for (i, mut unit) in sections.into_iter().enumerate() {
        if let Some(mut c) = carry.take() {
            c.blocks.append(&mut unit.blocks);
            unit = c;
        }
        let heading_only = unit.keep && unit.blocks.iter().all(|b| b.heading);
        if heading_only && i + 1 < count {
            carry = Some(unit);
        } else {
            units.push(unit);
        }
    }
    units
}

struct BlockBuilder<'a> {
    fonts: &'a Fonts,
    template: &'a Template,
    width: f32,
    keywords: &'a std::collections::HashSet<String>,
    path: &'a Path,
}

impl BlockBuilder<'_> {
    fn blocks(&self, blocks: &[Block]) -> Result<Vec<(VBlock, usize)>, Error> {
        let s = &self.template.settings;
        let mut stack: Vec<(u8, String)> = Vec::new();
        let mut out = Vec::with_capacity(blocks.len());
        for block in blocks {
            let ctx = TextContext {
                fonts: self.fonts,
                path: self.path,
                line: block.line,
                link_color: s.link_color,
                keywords: self.keywords,
            };
            let headings: Vec<String> = stack.iter().map(|(_, t)| t.clone()).collect();
            let vblock = match &block.kind {
                BlockKind::Heading { level, text } => {
                    stack.retain(|(l, _)| l < level);
                    let headings: Vec<String> = stack.iter().map(|(_, t)| t.clone()).collect();
                    let name = s.element_style(Element::Heading(*level), &headings).to_string();
                    stack.push((*level, crate::document::plain(text)));
                    let style = s.style(&name);
                    let lines = self.set(&ctx, text, style, self.width, false)?;
                    block_of(style, true, lines, &LineKind::Heading(*level), &name, block.line)
                }
                BlockKind::Paragraph(text) => {
                    let name = s.element_style(Element::Paragraph, &headings).to_string();
                    let style = s.style(&name);
                    let lines = self.set(&ctx, text, style, self.width, true)?;
                    block_of(style, false, lines, &LineKind::Paragraph, &name, block.line)
                }
                BlockKind::Bullets(items) => self.bullets(&ctx, items, &block.item_lines, &headings)?,
                BlockKind::Table { header, rows } => self.table(&ctx, header.as_ref(), rows, &headings)?,
            };
            out.push((vblock, block.line));
        }
        Ok(out)
    }

    fn set(&self, ctx: &TextContext<'_>, text: &Inline, style: &TextStyle, width: f32, justify: bool) -> Result<Vec<Line>, Error> {
        let p = text::build(ctx, text, style, justify)?;
        Ok(justify::set(self.fonts, &p, width, justify))
    }

    fn bullets(&self, ctx: &TextContext<'_>, items: &[Inline], item_lines: &[usize], headings: &[String]) -> Result<VBlock, Error> {
        let s = &self.template.settings;
        let name = s.element_style(Element::Bullet, headings).to_string();
        let style = s.style(&name);
        let b = &s.bullets;
        let face = faces::resolve(style).map_err(|m| Error::TemplateInvalid { template: self.template.name.clone(), message: m })?;
        let glyph = shape::shape(self.fonts, face, style.size, &b.glyph).map_err(|ch| Error::MissingGlyph {
            path: self.path.to_path_buf(),
            line: Some(ctx.line),
            ch,
            code: u32::from(ch),
        })?;
        let mut lines = Vec::new();
        for (k, item) in items.iter().enumerate() {
            let set = self.set(ctx, item, style, self.width - b.text_indent, true)?;
            let count = set.len();
            let source = item_lines.get(k).copied().unwrap_or(ctx.line);
            for (i, mut line) in set.into_iter().enumerate() {
                for r in &mut line.runs {
                    r.x += b.text_indent;
                }
                if i == 0 {
                    line.runs.insert(0, Run::from_shaped(&glyph, style.color, None, b.glyph_x));
                }
                let origin = Some(Origin { line: source, last: i + 1 == count });
                lines.push(VLine { line, leading: style.leading(), space_before: 0.0, kind: LineKind::Bullet, style: name.clone(), origin });
            }
        }
        Ok(VBlock { heading: false, space_before: style.space_before, space_after: style.space_after, lines })
    }

    fn table(&self, ctx: &TextContext<'_>, header: Option<&(Inline, Inline)>, rows: &[(Inline, Inline)], headings: &[String]) -> Result<VBlock, Error> {
        let s = &self.template.settings;
        let pick = |e: Element| s.element_style(e, headings).to_string();
        let (first_name, second_name, header_name) = (pick(Element::TableFirstColumn), pick(Element::Table), pick(Element::TableHeader));
        let (first_style, second_style, header_style) = (s.style(&first_name), s.style(&second_name), s.style(&header_name));
        let x1 = s.table.first_column_x;
        let mut all: Vec<(&Inline, &Inline, bool)> = header.iter().map(|(a, b)| (a, b, true)).collect();
        all.extend(rows.iter().map(|(a, b)| (a, b, false)));
        let mut firsts = Vec::with_capacity(all.len());
        for (a, _, is_header) in &all {
            let style = if *is_header { header_style } else { first_style };
            firsts.push(self.set(ctx, a, style, f32::MAX, false)?);
        }
        let widest = firsts.iter().flatten().map(Line::width).fold(0.0, f32::max);
        let x2 = s.table.second_column_x.unwrap_or(x1 + widest + 12.0);
        let mut lines = Vec::new();
        for ((_, b, is_header), first) in all.iter().zip(firsts) {
            let style = if *is_header { header_style } else { second_style };
            let seconds = self.set(ctx, b, style, (self.width - x2).max(1.0), false)?;
            let count = seconds.len().max(first.len());
            for k in 0..count {
                let mut line = Line::default();
                for (part, dx) in [(first.get(k), x1), (seconds.get(k), x2)] {
                    if let Some(part) = part {
                        line.height = line.height.max(part.height);
                        line.runs.extend(part.runs.iter().cloned().map(|mut r| {
                            r.x += dx;
                            r
                        }));
                    }
                }
                let leading = if *is_header { header_style.leading() } else { second_style.leading() };
                lines.push(VLine { line, leading, space_before: 0.0, kind: LineKind::Table, style: second_name.clone(), origin: None });
            }
        }
        Ok(VBlock { heading: false, space_before: second_style.space_before, space_after: second_style.space_after, lines })
    }
}

fn block_of(style: &TextStyle, heading: bool, lines: Vec<Line>, kind: &LineKind, name: &str, source: usize) -> VBlock {
    let count = lines.len();
    VBlock {
        heading,
        space_before: style.space_before,
        space_after: style.space_after,
        lines: lines
            .into_iter()
            .enumerate()
            .map(|(i, line)| VLine {
                line,
                leading: style.leading(),
                space_before: 0.0,
                kind: kind.clone(),
                style: name.to_string(),
                origin: Some(Origin { line: source, last: i + 1 == count }),
            })
            .collect(),
    }
}

struct Placer {
    pages: Vec<Page>,
    page: usize,
    baseline: f32,
    at_top: bool,
    drop_space: bool,
    prev_after: f32,
    prev_heading: bool,
    page_h: f32,
    first: Margins,
    later: Margins,
    top_skip: f32,
    warnings: Vec<Warning>,
}

#[derive(Clone, Copy)]
struct State {
    baseline: f32,
    at_top: bool,
    drop_space: bool,
    prev_after: f32,
    prev_heading: bool,
}

impl Placer {
    fn margins(&self, page: usize) -> Margins {
        if page == 0 { self.first } else { self.later }
    }

    fn bottom(&self) -> f32 {
        self.page_h - self.margins(self.page).bottom + 0.01
    }

    fn state(&self) -> State {
        State { baseline: self.baseline, at_top: self.at_top, drop_space: self.drop_space, prev_after: self.prev_after, prev_heading: self.prev_heading }
    }

    fn next_baseline(&self, st: &State, block: &VBlock, first_in_block: bool, vl: &VLine) -> f32 {
        if st.at_top {
            self.margins(self.page).top + self.top_skip.max(vl.line.height)
        } else if first_in_block {
            let skip = st.drop_space || (block.heading && st.prev_heading);
            let before = if skip { 0.0 } else { block.space_before };
            st.baseline + st.prev_after + before + vl.space_before + vl.leading
        } else {
            st.baseline + vl.space_before + vl.leading
        }
    }

    fn advance(st: &mut State, block: &VBlock) {
        st.prev_after = block.space_after;
        st.prev_heading = block.heading;
        st.drop_space = false;
    }

    /// Baselines for the unit if it fits on the current page.
    fn simulate(&self, unit: &Unit) -> Option<Vec<f32>> {
        let mut st = self.state();
        let mut out = Vec::new();
        for block in &unit.blocks {
            for (i, vl) in block.lines.iter().enumerate() {
                let b = self.next_baseline(&st, block, i == 0, vl);
                if b > self.bottom() {
                    return None;
                }
                out.push(b);
                st.baseline = b;
                st.at_top = false;
            }
            Self::advance(&mut st, block);
        }
        Some(out)
    }

    fn push(&mut self, vl: &VLine, baseline: f32) {
        let x = self.margins(self.page).left;
        self.pages[self.page].lines.push(PlacedLine { kind: vl.kind.clone(), style: vl.style.clone(), x, baseline, line: vl.line.clone(), origin: vl.origin });
    }

    fn new_page(&mut self) {
        self.page += 1;
        if self.pages.len() <= self.page {
            self.pages.push(Page::default());
        }
        self.at_top = true;
        self.drop_space = true;
    }

    fn commit(&mut self, unit: &Unit, baselines: &[f32]) {
        let mut k = 0;
        for block in &unit.blocks {
            for vl in &block.lines {
                self.push(vl, baselines[k]);
                self.baseline = baselines[k];
                self.at_top = false;
                k += 1;
            }
            let mut st = self.state();
            Self::advance(&mut st, block);
            self.set_state(st);
        }
    }

    fn set_state(&mut self, st: State) {
        self.prev_after = st.prev_after;
        self.prev_heading = st.prev_heading;
        self.drop_space = st.drop_space;
    }

    /// Places lines one by one, starting new pages as needed.
    fn place_lines(&mut self, block: &VBlock) {
        for (i, vl) in block.lines.iter().enumerate() {
            let mut b = self.next_baseline(&self.state(), block, i == 0, vl);
            if b > self.bottom() && !self.at_top {
                self.new_page();
                b = self.next_baseline(&self.state(), block, i == 0, vl);
            }
            self.push(vl, b);
            self.baseline = b;
            self.at_top = false;
        }
        let mut st = self.state();
        Self::advance(&mut st, block);
        self.set_state(st);
    }

    fn place_unit(&mut self, unit: &Unit) {
        if !unit.keep {
            for block in &unit.blocks {
                self.place_lines(block);
            }
            return;
        }
        if let Some(b) = self.simulate(unit) {
            self.commit(unit, &b);
            return;
        }
        if !self.at_top {
            self.new_page();
            if let Some(b) = self.simulate(unit) {
                self.commit(unit, &b);
                return;
            }
        }
        if unit.line > 0 {
            self.warnings.push(Warning::SectionSplit { line: unit.line });
        }
        for block in &unit.blocks {
            self.place_lines(block);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::lookup::Locations;

    fn render(src: &str, style: &str) -> Layout {
        let doc = Document::parse(Path::new("t.md"), src).unwrap();
        let t = Locations::default().load(style).unwrap();
        layout(&doc, &t, &Fonts::load()).unwrap()
    }

    const FRONT: &str = "+++\nname = \"Foo Bar\"\ntitle = \"Baz Engineer\"\ncity = \"CITY\"\nstate = \"ST\"\n\
        email = \"first.last@example.com\"\nphone = \"212-555-1212\"\nlinkedin = \"linkedin.com/in/foo-bar\"\n\
        github = \"github.com/foobar\"\n+++\n";

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.05
    }

    #[test]
    fn notes_without_front_matter_start_at_top_skip() {
        let l = render("# Foo\n\nLorem ipsum dolor sit amet.\n", "notes");
        assert_eq!(l.pages.len(), 1);
        let first = &l.pages[0].lines[0];
        assert_eq!(first.kind, LineKind::Heading(1));
        assert!(first.baseline >= 72.0 + 9.96 - 0.01);
        assert!(l.overflow_lines.is_none());
    }

    #[test]
    fn farmer_resume_vertical_rhythm_matches_specimen() {
        let src = format!("{FRONT}# Profile\n\nLorem ipsum dolor sit amet.\n\n# Experience\n\n## Foo Engineer, Bar — 1970–1972\n\nLorem ipsum.\n\n- one\n- two\n\n## Baz, Qux — 1972–1974\n\n- three\n");
        let l = render(&src, "farmer-resume");
        let lines = &l.pages[0].lines;
        let b: Vec<f32> = lines.iter().map(|x| x.baseline).collect();
        // Header rows: name → title 18.83, title → contacts 11.95.
        assert!(near(b[1] - b[0], 18.83), "{:?}", &b[..3]);
        assert!(near(b[2] - b[1], 11.95));
        // Contacts → Profile 25.91, Profile → body 18.39.
        assert!(near(b[3] - b[2], 25.91), "{}", b[3] - b[2]);
        assert!(near(b[4] - b[3], 18.39));
        // Paragraph → section 27.88; section → entry 20.38; entry → body 18.39.
        assert!(near(b[5] - b[4], 27.88), "{}", b[5] - b[4]);
        assert!(near(b[6] - b[5], 20.38), "{}", b[6] - b[5]);
        assert!(near(b[7] - b[6], 18.39));
        // Paragraph → bullets 17.93; bullets → next entry 27.89.
        assert!(near(b[8] - b[7], 17.93), "{}", b[8] - b[7]);
        assert!(near(b[10] - b[9], 27.88), "{}", b[10] - b[9]);
        assert_eq!(lines[3].style, "section");
        assert_eq!(lines[6].style, "entry");
        // Bullet glyph hangs at -2.77, text at 9.96.
        let bullet = &lines[8].line.runs;
        assert!(near(bullet[0].x, -2.77) && near(bullet[1].x, 9.96));
    }

    #[test]
    fn projects_override_and_table_geometry() {
        let src = format!("{FRONT}# Projects\n\n## quux\n\nLorem ipsum.\n\n# Technical Expertise\n\n| | |\n|---|---|\n| Foo: | bar, baz |\n| Qux: | quux |\n");
        let l = render(&src, "farmer-resume");
        let lines = &l.pages[0].lines;
        let project = lines.iter().find(|x| x.kind == LineKind::Heading(2)).unwrap();
        assert_eq!(project.style, "project");
        let tech = lines.iter().position(|x| x.line.text().contains("Expertise")).unwrap();
        assert!(near(lines[tech + 1].baseline - lines[tech].baseline, 15.8), "{}", lines[tech + 1].baseline - lines[tech].baseline);
        let row = &lines[tech + 1].line.runs;
        assert!(near(row[0].x, 5.98) && near(row[1].x, 98.89));
        assert_eq!(lines[tech].line.text(), "Technical Expertise");
    }

    #[test]
    fn running_header_and_overflow_on_page_three() {
        let para = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.\n\n";
        let src = format!("{FRONT}# Profile\n\n{}", para.repeat(40));
        let l = render(&src, "farmer-resume");
        assert!(l.pages.len() >= 3);
        let rh: Vec<_> = l.pages[1].lines.iter().filter(|x| x.kind == LineKind::Running).collect();
        assert_eq!(rh.len(), 1);
        assert!(near(rh[0].baseline, 47.09));
        assert!(rh[0].line.text().starts_with("Foo Bar") && rh[0].line.text().ends_with('2'));
        let body = l.pages[1].lines.iter().find(|x| x.kind != LineKind::Running).unwrap();
        assert!(body.baseline >= 72.0 + 9.96 - 0.01);
        assert!(l.overflow_lines.unwrap() > 0);
        assert!(l.pages[0].lines.iter().all(|x| x.baseline <= 792.0 - 72.0 + 0.02));
    }

    #[test]
    fn sections_move_to_the_next_page_whole() {
        let para = "Lorem ipsum dolor sit amet, consectetur adipiscing elit.\n\n";
        let src = format!("# A\n\n{}# B\n\n{}", para.repeat(30), para.repeat(6));
        let l = render(&src, "notes");
        let b_page = l.pages.iter().position(|p| p.lines.iter().any(|x| x.line.text() == "B")).unwrap();
        let b_lines = l.pages[b_page].lines.iter().filter(|x| x.kind == LineKind::Paragraph).count();
        assert!(b_lines >= 6, "section B kept together");
        assert!(l.warnings.is_empty());
    }

    #[test]
    fn long_section_is_split_with_warning() {
        let para = "Lorem ipsum dolor sit amet, consectetur adipiscing elit.\n\n";
        let src = format!("# A\n\n{}", para.repeat(80));
        let l = render(&src, "notes");
        assert!(l.pages.len() >= 2);
        assert_eq!(l.warnings, vec![Warning::SectionSplit { line: 1 }]);
    }

    #[test]
    fn cover_letter_rhythm_and_closing() {
        let src = "+++\nname = \"Foo Bar\"\ntitle = \"Baz Engineer\"\nemail = \"first.last@example.com\"\n\
            linkedin = \"linkedin.com/in/foo-bar\"\nphone = \"212-555-1212\"\ndate = \"January 1, 1970\"\n\
            company = \"Qux\"\ncompany_address = \"1 Foo St\\nBar City, ST 10001\"\nsalutation = \"Dear Qux team,\"\n\
            valediction = \"Sincerely,\"\n+++\nLorem ipsum dolor sit amet.\n\nConsectetur adipiscing elit.\n";
        let l = render(src, "farmer-cover");
        let b: Vec<f32> = l.pages[0].lines.iter().map(|x| x.baseline).collect();
        assert!(near(b[0], 81.96), "name at top_skip: {}", b[0]);
        assert!(near(b[5] - b[4], 14.08), "phone → date {}", b[5] - b[4]);
        assert!(near(b[6] - b[5], 23.91));
        assert!(near(b[9] - b[8], 29.88), "address → salutation {}", b[9] - b[8]);
        assert!(near(b[10] - b[9], 17.94), "salutation → body {}", b[10] - b[9]);
        let closing = l.pages[0].lines.iter().position(|x| x.kind == LineKind::Closing).unwrap();
        assert!(near(b[closing] - b[closing - 1], 41.84), "{}", b[closing] - b[closing - 1]);
        assert!(near(b[closing + 1] - b[closing], 29.89));
    }

    #[test]
    fn origins_mark_each_item_and_its_last_line() {
        let long = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.";
        let src = format!("{FRONT}# Profile\n\n{long}\n\n- one\n- {long}\n\n| | |\n|---|---|\n| Foo: | bar |\n");
        let l = render(&src, "farmer-resume");
        let lines = &l.pages[0].lines;
        assert!(lines.iter().filter(|x| matches!(x.kind, LineKind::Header | LineKind::Table)).all(|x| x.origin.is_none()));
        let of = |n: usize| lines.iter().filter_map(|x| x.origin).filter(|o| o.line == n).collect::<Vec<_>>();
        assert_eq!(of(11), [Origin { line: 11, last: true }], "heading");
        let para = of(13);
        assert!(para.len() >= 2 && para.last().unwrap().last && para.iter().filter(|o| o.last).count() == 1);
        assert_eq!(of(15), [Origin { line: 15, last: true }]);
        let item = of(16);
        assert!(item.len() >= 2 && item.iter().filter(|o| o.last).count() == 1 && item.last().unwrap().last);
    }

    #[test]
    fn an_item_split_across_pages_has_one_last_line() {
        let long = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.";
        let src = format!("# A\n\n{}", format!("{long} {long} {long}\n\n").repeat(20));
        let l = render(&src, "notes");
        assert!(l.pages.len() >= 2);
        let all: Vec<Origin> = l.pages.iter().flat_map(|p| p.lines.iter().filter_map(|x| x.origin)).collect();
        let mut items: Vec<usize> = all.iter().map(|o| o.line).collect();
        items.dedup();
        for n in items {
            assert_eq!(all.iter().filter(|o| o.line == n && o.last).count(), 1, "line {n}");
        }
    }

    #[test]
    fn group_glues_heading_only_sections() {
        let src = "intro\n\n# A\n\n## B\n\ntext\n\n# C\n";
        let doc = Document::parse(Path::new("t.md"), src).unwrap();
        let t = Locations::default().load("notes").unwrap();
        let fonts = Fonts::load();
        let kw = std::collections::HashSet::new();
        let builder = BlockBuilder { fonts: &fonts, template: &t, width: 468.0, keywords: &kw, path: Path::new("t.md") };
        let units = group(builder.blocks(&doc.blocks).unwrap());
        assert_eq!(units.len(), 3);
        assert!(!units[0].keep);
        assert_eq!(units[1].blocks.len(), 3, "A glued to B and its text");
        assert_eq!(units[2].blocks.len(), 1, "a trailing heading stands alone");
    }
}
