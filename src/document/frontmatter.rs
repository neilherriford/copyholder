//! Front matter: TOML between `+++` lines at the top of a document.
//! See contracts/files.md "Front matter" and data-model.md `FrontMatter`.

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::Error;

/// Parsed front matter (data-model.md `FrontMatter`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FrontMatter {
    pub doc_type: Option<String>,
    pub style: Option<String>,
    pub keywords: Vec<String>,
    /// Every non-reserved key; all values are strings.
    pub fields: BTreeMap<String, String>,
    /// Link targets given as `{ text = "...", url = "..." }`, which replace
    /// the template's link prefix for that field.
    pub urls: BTreeMap<String, String>,
}

/// A document split into its front matter and markdown body.
#[derive(Debug)]
pub struct Split<'a> {
    pub front: Option<FrontMatter>,
    pub body: &'a str,
    /// 1-based line number of the first body line in the source file.
    pub body_line: usize,
}

const DELIMITER: &str = "+++";

/// Splits `source` into front matter and body.
///
/// # Errors
/// YAML-style (`---`) front matter, an unclosed block, invalid TOML, or a
/// reserved or field key with the wrong type.
pub fn split<'a>(path: &Path, source: &'a str) -> Result<Split<'a>, Error> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut lines = source.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return Ok(Split { front: None, body: source, body_line: 1 });
    };
    match first.trim_end() {
        "---" => return Err(Error::YamlFrontMatter { path: path.to_path_buf() }),
        DELIMITER => {}
        _ => return Ok(Split { front: None, body: source, body_line: 1 }),
    }
    let mut offset = first.len();
    let mut line_no = 1;
    for line in lines {
        line_no += 1;
        if line.trim_end() == DELIMITER {
            let toml_text = &source[first.len()..offset];
            let front = parse(path, toml_text)?;
            let body = &source[offset + line.len()..];
            return Ok(Split { front: Some(front), body, body_line: line_no + 1 });
        }
        offset += line.len();
    }
    Err(Error::FrontMatter {
        path: path.to_path_buf(),
        line: 1,
        message: "the opening `+++` has no closing `+++` line".into(),
    })
}

fn parse(path: &Path, text: &str) -> Result<FrontMatter, Error> {
    let fail = |line: usize, message: String| Error::FrontMatter {
        path: path.to_path_buf(),
        line,
        message,
    };
    let table: toml::Table = toml::from_str(text).map_err(|e| {
        let line = e.span().map_or(0, |s| text[..s.start].matches('\n').count());
        fail(line + 2, e.message().to_string())
    })?;
    let line_of = |key: &str| {
        text.lines()
            .position(|l| l.trim_start().starts_with(key))
            .map_or(2, |i| i + 2)
    };
    let mut front = FrontMatter::default();
    for (key, value) in table {
        match (key.as_str(), value) {
            ("type", toml::Value::String(s)) => front.doc_type = Some(s),
            ("style", toml::Value::String(s)) => front.style = Some(s),
            ("keywords", toml::Value::Array(items)) => {
                for item in items {
                    match item {
                        toml::Value::String(s) => front.keywords.push(s),
                        other => {
                            return Err(fail(
                                line_of("keywords"),
                                format!("`keywords` must hold strings, found {}", other.type_str()),
                            ));
                        }
                    }
                }
            }
            ("type" | "style", other) => {
                return Err(fail(
                    line_of(&key),
                    format!("`{key}` must be a string, found {}", other.type_str()),
                ));
            }
            ("keywords", other) => {
                return Err(fail(
                    line_of("keywords"),
                    format!("`keywords` must be an array of strings, found {}", other.type_str()),
                ));
            }
            (_, toml::Value::String(s)) => {
                front.fields.insert(key, s);
            }
            (_, toml::Value::Table(t)) => {
                let (text, url) = linked_field(&key, t).map_err(|m| fail(line_of(&key), m))?;
                front.fields.insert(key.clone(), text);
                front.urls.insert(key, url);
            }
            (_, other) => {
                return Err(fail(
                    line_of(&key),
                    format!(
                        "`{key}` must be a string or {{ text = \"...\", url = \"...\" }}, found {}",
                        other.type_str()
                    ),
                ));
            }
        }
    }
    Ok(front)
}

/// Reads `{ text = "...", url = "..." }`: the text shown and the link target.
fn linked_field(key: &str, mut t: toml::Table) -> Result<(String, String), String> {
    let mut take = |name: &str| match t.remove(name) {
        Some(toml::Value::String(s)) if !s.trim().is_empty() => Ok(s),
        Some(other) if !other.is_str() => Err(format!("`{key}.{name}` must be a string, found {}", other.type_str())),
        _ => Err(format!("`{key}` needs a non-empty `{name}`, as in {{ text = \"...\", url = \"...\" }}")),
    };
    let text = take("text")?;
    let url = take("url")?;
    if let Some(extra) = t.keys().next() {
        return Err(format!("`{key}` has an unknown key `{extra}`; only `text` and `url` are allowed"));
    }
    Ok((text, url))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> &'static Path {
        Path::new("doc.md")
    }

    #[test]
    fn no_front_matter_returns_whole_body() {
        let s = split(p(), "# Hi\n").unwrap();
        assert!(s.front.is_none());
        assert_eq!(s.body, "# Hi\n");
        assert_eq!(s.body_line, 1);
        let s = split(p(), "").unwrap();
        assert!(s.front.is_none());
    }

    #[test]
    fn parses_reserved_keys_and_fields() {
        let src = "+++\ntype = \"resume\"\nstyle = \"farmer-resume\"\nkeywords = [\"Rust\", \"Go\"]\nname = \"Foo Bar\"\n+++\n# Profile\n";
        let s = split(p(), src).unwrap();
        let f = s.front.unwrap();
        assert_eq!(f.doc_type.as_deref(), Some("resume"));
        assert_eq!(f.style.as_deref(), Some("farmer-resume"));
        assert_eq!(f.keywords, vec!["Rust", "Go"]);
        assert_eq!(f.fields.get("name").map(String::as_str), Some("Foo Bar"));
        assert_eq!(s.body, "# Profile\n");
        assert_eq!(s.body_line, 7);
    }

    #[test]
    fn linked_fields_carry_text_and_url() {
        let src = "+++\ngithub = { text = \"github.com/foo\", url = \"https://github.com/foo?tab=repositories\" }\n+++\nx\n";
        let f = split(p(), src).unwrap().front.unwrap();
        assert_eq!(f.fields["github"], "github.com/foo");
        assert_eq!(f.urls["github"], "https://github.com/foo?tab=repositories");
    }

    #[test]
    fn bad_linked_fields_are_errors() {
        for (table, needle) in [
            ("{ text = \"a\" }", "needs a non-empty `url`"),
            ("{ url = \"a\" }", "needs a non-empty `text`"),
            ("{ text = \"a\", url = 1 }", "`github.url` must be a string"),
            ("{ text = \"a\", url = \"b\", alt = \"c\" }", "unknown key `alt`"),
        ] {
            let src = format!("+++\ngithub = {table}\n+++\nx\n");
            let e = split(p(), &src).unwrap_err().to_string();
            assert!(e.contains(needle), "{e}");
            assert!(e.contains(":2"), "{e}");
        }
    }

    #[test]
    fn multiline_field_values_are_kept() {
        let src = "+++\naddr = \"\"\"\n1 Foo St\nBar City\"\"\"\n+++\nx\n";
        let f = split(p(), src).unwrap().front.unwrap();
        assert_eq!(f.fields["addr"], "1 Foo St\nBar City");
    }

    #[test]
    fn yaml_front_matter_is_rejected_with_help() {
        let e = split(p(), "---\ntitle: x\n---\n").unwrap_err();
        assert!(matches!(e, Error::YamlFrontMatter { .. }));
    }

    #[test]
    fn unclosed_block_is_an_error() {
        let e = split(p(), "+++\nname = \"x\"\n").unwrap_err();
        assert!(e.to_string().contains("no closing"));
    }

    #[test]
    fn invalid_toml_reports_line() {
        let e = split(p(), "+++\nname = \"x\"\nbad = \n+++\n").unwrap_err();
        let Error::FrontMatter { line, .. } = e else { panic!("{e}") };
        assert_eq!(line, 3);
    }

    #[test]
    fn wrong_types_are_errors() {
        for (src, needle) in [
            ("+++\ntype = 3\n+++\n", "`type` must be a string"),
            ("+++\nstyle = true\n+++\n", "`style` must be a string"),
            ("+++\nkeywords = \"Rust\"\n+++\n", "array of strings"),
            ("+++\nkeywords = [1]\n+++\n", "must hold strings"),
            ("+++\nyear = 1970\n+++\n", "`year` must be a string"),
        ] {
            let e = split(p(), src).unwrap_err();
            assert!(e.to_string().contains(needle), "{e}");
        }
    }

    #[test]
    fn byte_order_mark_is_ignored() {
        let s = split(p(), "\u{feff}+++\nname = \"x\"\n+++\nbody\n").unwrap();
        assert!(s.front.is_some());
    }
}
