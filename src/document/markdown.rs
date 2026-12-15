//! Markdown body → blocks (FR-003, FR-003a, FR-003b).

use std::path::Path;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use super::{Block, BlockKind, Inline, Span};
use crate::error::Error;

/// Parses a markdown body into blocks. `body_line` is the source line of the
/// body's first line, so errors and blocks carry source line numbers.
///
/// # Errors
/// Any element outside FR-003, or a table without exactly two columns.
pub fn parse(path: &Path, body: &str, body_line: usize) -> Result<Vec<Block>, Error> {
    let mut b = Builder {
        path,
        body,
        body_line,
        blocks: Vec::new(),
        inline: None,
        bold: 0,
        italic: 0,
        link: None,
        block_line: 0,
        list: None,
        table: None,
        heading: 0,
    };
    let options = Options::ENABLE_TABLES | Options::ENABLE_SMART_PUNCTUATION;
    for (event, range) in Parser::new_ext(body, options).into_offset_iter() {
        b.event(event, range.start)?;
    }
    Ok(promote_headings(b.blocks))
}

/// Makes heading levels relative: the shallowest heading in the document
/// becomes level 1, so `##` sections with `###` entries style the same as
/// `#` sections with `##` entries.
fn promote_headings(mut blocks: Vec<Block>) -> Vec<Block> {
    let top = blocks
        .iter()
        .filter_map(|b| match b.kind {
            BlockKind::Heading { level, .. } => Some(level),
            _ => None,
        })
        .min()
        .unwrap_or(1);
    for b in &mut blocks {
        if let BlockKind::Heading { level, .. } = &mut b.kind {
            *level -= top - 1;
        }
    }
    blocks
}

struct ListBuild {
    line: usize,
    items: Vec<Inline>,
    lines: Vec<usize>,
}

struct TableBuild {
    line: usize,
    header: Vec<Inline>,
    rows: Vec<Vec<Inline>>,
    row: Vec<Inline>,
}

struct Builder<'a> {
    path: &'a Path,
    body: &'a str,
    body_line: usize,
    blocks: Vec<Block>,
    inline: Option<Inline>,
    bold: u32,
    italic: u32,
    link: Option<String>,
    block_line: usize,
    list: Option<ListBuild>,
    table: Option<TableBuild>,
    heading: u8,
}

impl Builder<'_> {
    fn line(&self, offset: usize) -> usize {
        self.body_line + self.body[..offset].matches('\n').count()
    }

    fn unsupported(&self, offset: usize, element: &str) -> Error {
        Error::Unsupported {
            path: self.path.to_path_buf(),
            line: self.line(offset),
            element: element.to_string(),
        }
    }

    fn take_inline(&mut self) -> Inline {
        let mut inline = self.inline.take().unwrap_or_default();
        trim(&mut inline);
        inline
    }

    fn event(&mut self, event: Event<'_>, offset: usize) -> Result<(), Error> {
        match event {
            Event::Start(tag) => self.start(tag, offset),
            Event::End(tag) => {
                self.end(tag);
                Ok(())
            }
            Event::Text(text) => {
                self.push_text(&text);
                Ok(())
            }
            Event::SoftBreak => {
                self.push_text(" ");
                Ok(())
            }
            Event::HardBreak => Err(self.unsupported(
                offset,
                "hard line break (two trailing spaces or a trailing backslash)",
            )),
            Event::Code(_) => Err(self.unsupported(offset, "inline code")),
            Event::Html(_) | Event::InlineHtml(_) => Err(self.unsupported(offset, "HTML")),
            Event::Rule => Err(self.unsupported(offset, "horizontal rule")),
            Event::FootnoteReference(_) => Err(self.unsupported(offset, "footnote")),
            Event::TaskListMarker(_) => Err(self.unsupported(offset, "task list")),
            Event::InlineMath(_) | Event::DisplayMath(_) => Err(self.unsupported(offset, "math")),
        }
    }

    fn start(&mut self, tag: Tag<'_>, offset: usize) -> Result<(), Error> {
        match tag {
            Tag::Paragraph => {
                if self.list.is_none() {
                    self.block_line = self.line(offset);
                    self.inline = Some(Vec::new());
                }
            }
            Tag::Heading { level, .. } => {
                self.heading = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    HeadingLevel::H3 => 3,
                    _ => return Err(self.unsupported(offset, "heading deeper than ###")),
                };
                self.block_line = self.line(offset);
                self.inline = Some(Vec::new());
            }
            Tag::List(Some(_)) => return Err(self.unsupported(offset, "numbered list")),
            Tag::List(None) => {
                if self.list.is_some() {
                    return Err(self.unsupported(offset, "nested list"));
                }
                self.list = Some(ListBuild { line: self.line(offset), items: Vec::new(), lines: Vec::new() });
            }
            Tag::Item => {
                let line = self.line(offset);
                if let Some(list) = &mut self.list {
                    list.lines.push(line);
                }
                self.inline = Some(Vec::new());
            }
            Tag::TableCell => self.inline = Some(Vec::new()),
            Tag::Table(alignments) => {
                if alignments.len() != 2 {
                    return Err(Error::TableColumns {
                        path: self.path.to_path_buf(),
                        line: self.line(offset),
                        count: alignments.len(),
                    });
                }
                self.table = Some(TableBuild {
                    line: self.line(offset),
                    header: Vec::new(),
                    rows: Vec::new(),
                    row: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow => {}
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Link { dest_url, .. } => self.link = Some(dest_url.to_string()),
            Tag::BlockQuote(_) => return Err(self.unsupported(offset, "block quote")),
            Tag::CodeBlock(_) => return Err(self.unsupported(offset, "code block")),
            Tag::HtmlBlock => return Err(self.unsupported(offset, "HTML")),
            Tag::Image { .. } => return Err(self.unsupported(offset, "image")),
            Tag::FootnoteDefinition(_) => return Err(self.unsupported(offset, "footnote")),
            Tag::Strikethrough => return Err(self.unsupported(offset, "strikethrough")),
            Tag::Superscript | Tag::Subscript => {
                return Err(self.unsupported(offset, "superscript or subscript"));
            }
            Tag::MetadataBlock(_) => {
                return Err(self.unsupported(offset, "metadata block (front matter must be on line 1)"));
            }
            Tag::DefinitionList | Tag::DefinitionListTitle | Tag::DefinitionListDefinition => {
                return Err(self.unsupported(offset, "definition list"));
            }
        }
        Ok(())
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                if self.list.is_none() {
                    let text = self.take_inline();
                    self.blocks.push(Block { line: self.block_line, kind: BlockKind::Paragraph(text), item_lines: Vec::new() });
                }
            }
            TagEnd::Heading(_) => {
                let text = self.take_inline();
                let level = self.heading;
                self.blocks.push(Block { line: self.block_line, kind: BlockKind::Heading { level, text }, item_lines: Vec::new() });
            }
            TagEnd::Item => {
                let text = self.take_inline();
                if let Some(list) = &mut self.list {
                    list.items.push(text);
                }
            }
            TagEnd::List(_) => {
                if let Some(list) = self.list.take() {
                    self.blocks.push(Block { line: list.line, kind: BlockKind::Bullets(list.items), item_lines: list.lines });
                }
            }
            TagEnd::TableCell => {
                let text = self.take_inline();
                if let Some(table) = &mut self.table {
                    table.row.push(text);
                }
            }
            TagEnd::TableHead => {
                if let Some(table) = &mut self.table {
                    table.header = std::mem::take(&mut table.row);
                }
            }
            TagEnd::TableRow => {
                if let Some(table) = &mut self.table {
                    let row = std::mem::take(&mut table.row);
                    table.rows.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.blocks.push(finish_table(table));
                }
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Link => self.link = None,
            _ => {}
        }
    }

    fn push_text(&mut self, text: &str) {
        let (bold, italic, link) = (self.bold > 0, self.italic > 0, self.link.clone());
        let Some(inline) = &mut self.inline else { return };
        if let Some(last) = inline.last_mut()
            && last.bold == bold
            && last.italic == italic
            && last.link == link
        {
            last.text.push_str(text);
            return;
        }
        inline.push(Span { text: text.to_string(), bold, italic, link });
    }
}

fn finish_table(table: TableBuild) -> Block {
    let pair = |mut cells: Vec<Inline>| {
        cells.resize_with(2, Vec::new);
        let second = cells.pop().unwrap_or_default();
        let first = cells.pop().unwrap_or_default();
        (first, second)
    };
    let header_empty = table.header.iter().all(|c| super::plain(c).trim().is_empty());
    let header = if header_empty { None } else { Some(pair(table.header)) };
    let rows = table.rows.into_iter().map(pair).collect();
    Block { line: table.line, kind: BlockKind::Table { header, rows }, item_lines: Vec::new() }
}

fn trim(inline: &mut Inline) {
    if let Some(first) = inline.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = inline.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    inline.retain(|s| !s.text.is_empty());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::plain;

    fn blocks(src: &str) -> Vec<Block> {
        parse(Path::new("d.md"), src, 1).unwrap()
    }

    fn err(src: &str) -> Error {
        parse(Path::new("d.md"), src, 10).unwrap_err()
    }

    #[test]
    fn headings_paragraphs_and_lines() {
        let b = blocks("# One\n\nSome *text* and **bold**.\n\n### Three\n");
        assert_eq!(b.len(), 3);
        assert!(matches!(&b[0].kind, BlockKind::Heading { level: 1, .. }));
        assert_eq!(b[1].line, 3);
        let BlockKind::Paragraph(p) = &b[1].kind else { panic!() };
        assert_eq!(plain(p), "Some text and bold.");
        assert!(p.iter().any(|s| s.italic && s.text == "text"));
        assert!(p.iter().any(|s| s.bold && s.text == "bold"));
        assert!(matches!(&b[2].kind, BlockKind::Heading { level: 3, .. }));
    }

    #[test]
    fn heading_levels_are_relative_to_the_shallowest() {
        let b = blocks("## Experience\n\n### Foo, Bar\n\n## Education\n");
        let levels: Vec<u8> = b
            .iter()
            .filter_map(|b| match b.kind {
                BlockKind::Heading { level, .. } => Some(level),
                _ => None,
            })
            .collect();
        assert_eq!(levels, [1, 2, 1]);
    }

    #[test]
    fn soft_breaks_become_spaces_and_spans_merge() {
        let b = blocks("one\ntwo\n");
        let BlockKind::Paragraph(p) = &b[0].kind else { panic!() };
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].text, "one two");
    }

    #[test]
    fn smart_punctuation() {
        let b = blocks("Foo -- Bar --- \"baz\" it's\n");
        assert_eq!(plain(match &b[0].kind { BlockKind::Paragraph(p) => p, _ => panic!() }),
            "Foo – Bar — \u{201c}baz\u{201d} it\u{2019}s");
    }

    #[test]
    fn links_keep_destination() {
        let b = blocks("see [quux](https://example.com/q)\n");
        let BlockKind::Paragraph(p) = &b[0].kind else { panic!() };
        assert_eq!(p[1].link.as_deref(), Some("https://example.com/q"));
        assert_eq!(p[1].text, "quux");
    }

    #[test]
    fn bullets_tight_and_loose() {
        let b = blocks("- one\n- two\n\n- three\n");
        let BlockKind::Bullets(items) = &b[0].kind else { panic!() };
        assert_eq!(items.iter().map(|i| plain(i)).collect::<Vec<_>>(), ["one", "two", "three"]);
    }

    #[test]
    fn bullet_items_keep_their_source_lines() {
        let b = parse(Path::new("d.md"), "intro\n\n- one\n- two **bold** and\n  wrapped\n- three\n", 5).unwrap();
        assert_eq!(b[1].item_lines, [7, 8, 10]);
        let BlockKind::Bullets(items) = &b[1].kind else { panic!() };
        assert_eq!(plain(&items[1]), "two bold and wrapped");
        assert!(b[0].item_lines.is_empty());
    }

    #[test]
    fn table_with_header_and_without() {
        let b = blocks("| | |\n|---|---|\n| Foo: | bar |\n| Baz: | qux |\n");
        let BlockKind::Table { header, rows } = &b[0].kind else { panic!() };
        assert!(header.is_none());
        assert_eq!(rows.len(), 2);
        assert_eq!(plain(&rows[1].0), "Baz:");
        let b = blocks("| Skill | Years |\n|---|---|\n| Foo | 1970 |\n");
        let BlockKind::Table { header, .. } = &b[0].kind else { panic!() };
        assert_eq!(plain(&header.as_ref().unwrap().0), "Skill");
    }

    #[test]
    fn three_column_table_is_an_error() {
        let e = err("text\n\n| a | b | c |\n|---|---|---|\n| 1 | 2 | 3 |\n");
        let Error::TableColumns { line, count, .. } = e else { panic!("{e}") };
        assert_eq!((line, count), (12, 3));
    }

    #[test]
    fn unsupported_elements_name_line() {
        for (src, needle, line) in [
            ("ok\n\n```\ncode\n```\n", "code block", 12),
            ("> quote\n", "block quote", 10),
            ("![img](a.png)\n", "image", 10),
            ("1. one\n", "numbered list", 10),
            ("- a\n  - b\n", "nested list", 11),
            ("#### deep\n", "deeper than ###", 10),
            ("a `code` b\n", "inline code", 10),
            ("<b>x</b>\n", "HTML", 10),
            ("a\n\n***\n", "horizontal rule", 12),
            ("line one  \nline two\n", "hard line break", 10),
        ] {
            let e = err(src);
            let Error::Unsupported { line: l, element, .. } = &e else { panic!("{src}: {e}") };
            assert!(element.contains(needle), "{src}: {element}");
            assert_eq!(*l, line, "{src}");
        }
    }

    #[test]
    fn errors_explain_what_is_supported() {
        let e = err("```\ncode\n```\n");
        assert_eq!(e.to_string(), "d.md:10: unsupported markdown: code block");
        for needle in ["headings", "bullets", "two-column tables", "paragraphs", "**bold**", "*italic*", "[links](url)"] {
            assert!(e.help().contains(needle), "{needle}");
        }
        let e = err("| a | b | c |\n|---|---|---|\n");
        assert_eq!(e.to_string(), "d.md:10: table has 3 columns");
        assert!(e.help().contains("exactly two columns"));
        let e = err("| a |\n|---|\n");
        assert!(e.to_string().ends_with("table has 1 column"));
    }

    #[test]
    fn more_rejected_elements() {
        for (src, needle) in [
            ("a[^1]\n\n[^1]: note\n", "footnote"),
            ("~~gone~~\n", "strikethrough"),
        ] {
            // Not enabled as extensions, so these parse as plain text.
            assert!(parse(Path::new("d.md"), src, 1).is_ok(), "{needle}");
        }
        let e = err("    indented code\n");
        assert!(e.to_string().contains("code block"));
    }
}
