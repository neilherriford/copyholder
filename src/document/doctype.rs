//! Document type and style resolution (FR-004a, FR-005;
//! data-model.md `DocType` / `StyleName`).

use std::path::Path;

use super::Document;
use crate::error::Error;

/// The resolved type and style of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kind {
    pub doc_type: String,
    pub style: String,
}

/// Resolves a document's type (explicit, else inferred from its file name)
/// and its style (explicit, else the type).
///
/// # Errors
/// No explicit type and no type matches the file name.
pub fn resolve(doc: &Document, types: &[String]) -> Result<Kind, Error> {
    let front = doc.front.as_ref();
    let doc_type = match front.and_then(|f| f.doc_type.clone()) {
        Some(t) => t,
        None => infer(&doc.path, types).ok_or_else(|| Error::UnknownType {
            path: doc.path.clone(),
            available: types.to_vec(),
        })?,
    };
    let style = front.and_then(|f| f.style.clone()).unwrap_or_else(|| doc_type.clone());
    Ok(Kind { doc_type, style })
}

/// The longest type equal to the file stem or prefixing it as `<type>-` / `<type>_`.
#[must_use]
pub fn infer(path: &Path, types: &[String]) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy().to_lowercase();
    types
        .iter()
        .filter(|t| {
            let t = t.to_lowercase();
            stem == t
                || stem
                    .strip_prefix(t.as_str())
                    .is_some_and(|rest| rest.starts_with('-') || rest.starts_with('_'))
        })
        .max_by_key(|t| t.len())
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types() -> Vec<String> {
        ["resume", "cover-letter", "cover", "notes"].map(String::from).to_vec()
    }

    #[test]
    fn infers_longest_matching_type() {
        let t = types();
        assert_eq!(infer(Path::new("Resume.md"), &t).as_deref(), Some("resume"));
        assert_eq!(infer(Path::new("cover-letter-acme.md"), &t).as_deref(), Some("cover-letter"));
        assert_eq!(infer(Path::new("notes_foo.md"), &t).as_deref(), Some("notes"));
        assert_eq!(infer(Path::new("resumes.md"), &t), None);
        assert_eq!(infer(Path::new("bar.md"), &t), None);
    }

    #[test]
    fn explicit_type_and_style_win() {
        let doc = Document::parse(
            Path::new("notes.md"),
            "+++\ntype = \"resume\"\nstyle = \"farmer-resume\"\n+++\nx\n",
        )
        .unwrap();
        let k = resolve(&doc, &types()).unwrap();
        assert_eq!(k, Kind { doc_type: "resume".into(), style: "farmer-resume".into() });
    }

    #[test]
    fn style_defaults_to_type() {
        let doc = Document::parse(Path::new("cover-letter-x.md"), "x\n").unwrap();
        let k = resolve(&doc, &types()).unwrap();
        assert_eq!(k.style, "cover-letter");
    }

    #[test]
    fn unknown_type_lists_types() {
        let doc = Document::parse(Path::new("foo.md"), "x\n").unwrap();
        let e = resolve(&doc, &types()).unwrap_err();
        assert!(e.help().contains("cover-letter"));
    }
}
