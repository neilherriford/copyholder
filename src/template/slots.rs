//! Slot text: literals, `{field}`, `{page}`, `{{`/`}}` escapes and newlines
//! (contracts/files.md "Slots and rows"; data-model.md `Slot.lines`).

use std::collections::BTreeMap;

use crate::error::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Literal(String),
    Field(String),
    Page,
}

/// A header slot: lines of parts, drawn in one named style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub lines: Vec<Vec<Part>>,
    pub style: String,
}

/// Expanded slot text, with the link target of field text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub link: Option<String>,
}

/// Parses slot text. An unmatched `{` is kept as literal text.
#[must_use]
pub fn parse(text: &str, style: String) -> Slot {
    let lines = text.split('\n').map(parse_line).collect();
    Slot { lines, style }
}

fn parse_line(line: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if let Some(r) = rest.strip_prefix("{{") {
            literal.push('{');
            rest = r;
        } else if let Some(r) = rest.strip_prefix("}}") {
            literal.push('}');
            rest = r;
        } else if c == '{'
            && let Some(end) = rest.find('}')
        {
            let name = &rest[1..end];
            if !literal.is_empty() {
                parts.push(Part::Literal(std::mem::take(&mut literal)));
            }
            parts.push(if name == "page" { Part::Page } else { Part::Field(name.to_string()) });
            rest = &rest[end + 1..];
        } else {
            literal.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !literal.is_empty() {
        parts.push(Part::Literal(literal));
    }
    parts
}

impl Slot {
    /// The field names this slot uses.
    pub fn fields(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().flatten().filter_map(|p| match p {
            Part::Field(name) => Some(name.as_str()),
            _ => None,
        })
    }

    /// Replaces fields and the page number. A field value containing line
    /// breaks continues on new lines.
    ///
    /// # Errors
    /// A field the document doesn't have ([`Error::MissingField`]).
    pub fn expand(
        &self,
        template: &str,
        fields: &BTreeMap<String, String>,
        urls: &BTreeMap<String, String>,
        links: &BTreeMap<String, String>,
        page: usize,
    ) -> Result<Vec<Vec<Piece>>, Error> {
        let mut out = Vec::new();
        for line in &self.lines {
            let mut current: Vec<Piece> = Vec::new();
            for part in line {
                match part {
                    Part::Literal(s) => current.push(Piece { text: s.clone(), link: None }),
                    Part::Page => current.push(Piece { text: page.to_string(), link: None }),
                    Part::Field(name) => {
                        let value = fields.get(name).ok_or_else(|| Error::MissingField {
                            template: template.into(),
                            field: name.clone(),
                        })?;
                        let link = urls
                            .get(name)
                            .map(|url| url.trim().to_string())
                            .or_else(|| links.get(name).map(|prefix| format!("{prefix}{}", value.trim())));
                        let mut value_lines = value.split('\n');
                        if let Some(first) = value_lines.next() {
                            current.push(Piece { text: first.trim_end().to_string(), link: link.clone() });
                        }
                        for next in value_lines {
                            out.push(std::mem::take(&mut current));
                            current.push(Piece { text: next.trim_end().to_string(), link: link.clone() });
                        }
                    }
                }
            }
            out.push(current);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
    }

    fn text(lines: &[Vec<Piece>]) -> Vec<String> {
        lines.iter().map(|l| l.iter().map(|p| p.text.as_str()).collect()).collect()
    }

    #[test]
    fn parses_fields_page_escapes_and_lines() {
        let s = parse("{city}, {state}\n{{page}} {page}", "body".into());
        assert_eq!(s.lines.len(), 2);
        assert_eq!(s.lines[0], vec![
            Part::Field("city".into()),
            Part::Literal(", ".into()),
            Part::Field("state".into()),
        ]);
        assert_eq!(s.lines[1], vec![Part::Literal("{page} ".into()), Part::Page]);
        assert_eq!(s.fields().collect::<Vec<_>>(), ["city", "state"]);
        assert_eq!(parse("a { b", "x".into()).lines[0], vec![Part::Literal("a { b".into())]);
        assert_eq!(parse("}}", "x".into()).lines[0], vec![Part::Literal("}".into())]);
    }

    #[test]
    fn expands_fields_links_and_multiline_values() {
        let s = parse("{company}\n{addr}", "body".into());
        let fields = map(&[("company", "Qux"), ("addr", "1 Foo St\nBar City, ST")]);
        let lines = s.expand("t", &fields, &BTreeMap::new(), &BTreeMap::new(), 1).unwrap();
        assert_eq!(text(&lines), ["Qux", "1 Foo St", "Bar City, ST"]);

        let s = parse("{email}  |  p{page}", "body".into());
        let fields = map(&[("email", "first.last@example.com")]);
        let prefixes = map(&[("email", "mailto:")]);
        let lines = s.expand("t", &fields, &BTreeMap::new(), &prefixes, 2).unwrap();
        assert_eq!(text(&lines), ["first.last@example.com  |  p2"]);
        assert_eq!(lines[0][0].link.as_deref(), Some("mailto:first.last@example.com"));
        assert_eq!(lines[0][1].link, None);
    }

    #[test]
    fn a_field_url_replaces_the_prefix() {
        let s = parse("{github}", "body".into());
        let fields = map(&[("github", "github.com/foo")]);
        let urls = map(&[("github", "https://github.com/foo?tab=repositories")]);
        let prefixes = map(&[("github", "https://")]);
        let lines = s.expand("t", &fields, &urls, &prefixes, 1).unwrap();
        assert_eq!(text(&lines), ["github.com/foo"]);
        assert_eq!(lines[0][0].link.as_deref(), Some("https://github.com/foo?tab=repositories"));
    }

    #[test]
    fn missing_field_is_an_error() {
        let s = parse("{github}", "body".into());
        let e = s.expand("farmer-resume", &BTreeMap::new(), &BTreeMap::new(), &BTreeMap::new(), 1).unwrap_err();
        assert!(e.to_string().contains("github"));
    }
}
