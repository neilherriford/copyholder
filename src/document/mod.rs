//! A parsed document (data-model.md `Document`).

pub mod doctype;
pub mod frontmatter;
pub mod markdown;

use std::path::{Path, PathBuf};

pub use frontmatter::FrontMatter;

use crate::error::Error;

/// A run of text with one inline style (data-model.md `Inline`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub link: Option<String>,
}

pub type Inline = Vec<Span>;

/// The plain text of an inline sequence.
#[must_use]
pub fn plain(inline: &[Span]) -> String {
    inline.iter().map(|s| s.text.as_str()).collect()
}

/// One block of the body (data-model.md `Block`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    Heading { level: u8, text: Inline },
    Paragraph(Inline),
    Bullets(Vec<Inline>),
    Table { header: Option<(Inline, Inline)>, rows: Vec<(Inline, Inline)> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// 1-based source line where the block starts.
    pub line: usize,
    pub kind: BlockKind,
    /// For bullets, each item's 1-based source line; empty otherwise.
    pub item_lines: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub path: PathBuf,
    pub front: Option<FrontMatter>,
    pub blocks: Vec<Block>,
}

impl Document {
    /// Parses a document's source text.
    ///
    /// # Errors
    /// Invalid front matter, unsupported markdown, or an empty body
    /// (data-model.md `Document.blocks` must not be empty).
    pub fn parse(path: &Path, source: &str) -> Result<Self, Error> {
        let split = frontmatter::split(path, source)?;
        let blocks = markdown::parse(path, split.body, split.body_line)?;
        if blocks.is_empty() {
            return Err(Error::EmptyDocument { path: path.to_path_buf() });
        }
        Ok(Self { path: path.to_path_buf(), front: split.front, blocks })
    }

    /// Reads and parses a document file.
    ///
    /// # Errors
    /// The file cannot be read, or [`Document::parse`] fails.
    pub fn read(path: &Path) -> Result<Self, Error> {
        let source = std::fs::read_to_string(path)
            .map_err(|source| Error::Read { path: path.to_path_buf(), source })?;
        Self::parse(path, &source)
    }

    #[must_use]
    pub fn keywords(&self) -> &[String] {
        self.front.as_ref().map_or(&[], |f| f.keywords.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_documents_are_errors() {
        for src in ["", "\n\n", "+++\nname = \"x\"\n+++\n"] {
            let e = Document::parse(Path::new("e.md"), src).unwrap_err();
            assert!(matches!(e, Error::EmptyDocument { .. }), "{src:?}");
        }
    }

    #[test]
    fn body_lines_are_offset_by_front_matter() {
        let d = Document::parse(Path::new("d.md"), "+++\nkeywords = [\"Rust\"]\n+++\n\n# Hi\n").unwrap();
        assert_eq!(d.blocks[0].line, 5);
        assert_eq!(d.keywords(), ["Rust"]);
    }

    #[test]
    fn read_missing_file_is_an_error() {
        let e = Document::read(Path::new("/nonexistent/x.md")).unwrap_err();
        assert!(matches!(e, Error::Read { .. }));
    }

    #[test]
    fn keywords_default_to_empty() {
        let d = Document::parse(Path::new("d.md"), "x\n").unwrap();
        assert!(d.keywords().is_empty());
    }
}
