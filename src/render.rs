//! The render pipeline: parse → template → layout → PDF, written atomically
//! (FR-001, FR-002, FR-009).

use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::cache::{self, Cache, RenderRecord};
use crate::document::{Document, doctype, frontmatter};
use crate::error::{Error, Warning};
use crate::spell::{self, Checker, UserDictionary};
use crate::layout::faces::Fonts;
use crate::layout::paginate;
use crate::pdf;
use crate::template::lookup::Locations;

/// The result of a successful render.
#[derive(Debug)]
pub struct Outcome {
    pub pdf: PathBuf,
    /// Pages written; `None` when the PDF was already up to date.
    pub pages: Option<usize>,
    pub warnings: Vec<Warning>,
}

/// Where templates, dictionaries and render records come from, and the
/// spell checker to use.
pub struct Context {
    pub locations: Locations,
    pub cache: Cache,
    pub checker: Box<dyn Checker>,
}

/// Renders `path` next to itself, looking templates up from its folder.
///
/// # Errors
/// Any [`Error`]; on error the previous PDF, if any, is left unchanged.
pub fn render(path: &Path) -> Result<Outcome, Error> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let mut ctx = Context { locations: Locations::discover(&dir), cache: Cache::discover(), checker: spell::system() };
    render_with(path, &mut ctx)
}

/// Parses `text` as the document at `path` and loads its template: the steps `render` and
/// `fit` share before layout (specs/006-fit-page-limit research R1).
///
/// # Errors
/// Document, type or template errors.
pub fn prepare(path: &Path, text: &str, locations: &Locations) -> Result<(Document, doctype::Kind, crate::template::Template), Error> {
    let doc = Document::parse(path, text)?;
    let kind = doctype::resolve(&doc, &locations.available_styles())?;
    let template = locations.load(&kind.style)?;
    Ok((doc, kind, template))
}

/// Renders `path` with the given context.
///
/// # Errors
/// Any [`Error`]; on error the previous PDF, if any, is left unchanged.
pub fn render_with(path: &Path, ctx: &mut Context) -> Result<Outcome, Error> {
    let source = std::fs::read(path).map_err(|source| Error::Read { path: path.to_path_buf(), source })?;
    let text = String::from_utf8_lossy(&source);
    let (doc, kind, template) = prepare(path, &text, &ctx.locations)?;

    let split = frontmatter::split(path, &text)?;
    let accepted = UserDictionary::load(&ctx.locations.dictionaries())?;
    let mut warnings = spell::check(split.body, split.body_line, ctx.checker.as_mut(), &accepted);
    if let Some(front) = &doc.front {
        let used = template.settings.fields();
        for name in front.fields.keys() {
            if !used.contains(&name.as_str()) {
                warnings.push(Warning::UnusedField { name: name.clone() });
            }
        }
    }

    let out = path.with_extension("pdf");
    let input = cache::input_hash(&source, &template.text, &format!("{:?}", template.source));
    if cache::up_to_date(ctx.cache.load(path).as_ref(), &input, &out) {
        return Ok(Outcome { pdf: out, pages: None, warnings });
    }

    let fonts = Fonts::load();
    let layout = paginate::layout(&doc, &template, &fonts)?;
    warnings.extend(layout.warnings.iter().cloned());
    if let (Some(lines), Some(limit)) = (layout.overflow_lines, template.settings.page_limit) {
        return Err(Error::OverLimit { path: path.to_path_buf(), lines, limit });
    }

    let name = doc.front.as_ref().and_then(|f| f.fields.get("name")).map(|n| n.trim().to_string());
    let description = describe(&kind.doc_type);
    let info = pdf::Info {
        title: Some(name.as_ref().map_or_else(|| description.clone(), |n| format!("{n}: {description}"))),
        author: name,
        description: Some(description),
        keywords: doc.keywords().to_vec(),
        id: input.clone(),
    };
    let bytes = pdf::write(&layout, &info)?;
    write_atomically(&out, &bytes)?;
    let record = RenderRecord { input_hash: input, pdf_hash: blake3::hash(&bytes).to_hex().to_string() };
    // A record that can't be saved only means the next render isn't skipped.
    let _ = ctx.cache.store(path, &record);
    Ok(Outcome { pdf: out, pages: Some(layout.pages.len()), warnings })
}

/// A document type as words for the PDF's metadata: `cover-letter` → `Cover Letter`.
fn describe(doc_type: &str) -> String {
    doc_type
        .split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Writes through a temporary file in the same folder, then renames it over
/// `path`, so a failure never leaves a partial or changed PDF.
fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let fail = |source: std::io::Error| Error::Write { path: path.to_path_buf(), source };
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(fail)?;
    tmp.write_all(bytes).map_err(fail)?;
    tmp.as_file().sync_all().map_err(fail)?;
    tmp.persist(path).map_err(|e| fail(e.error))?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn document_types_read_as_words() {
        assert_eq!(describe("resume"), "Resume");
        assert_eq!(describe("cover-letter"), "Cover Letter");
        assert_eq!(describe("farmer_cover"), "Farmer Cover");
    }

    /// Accepts every word.
    pub(crate) struct AcceptAll;

    impl Checker for AcceptAll {
        fn misspelled(&mut self, _: &str) -> Vec<String> {
            Vec::new()
        }
    }

    pub(crate) fn ctx() -> Context {
        Context { locations: Locations::default(), cache: Cache::new(None), checker: Box::new(AcceptAll) }
    }

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn renders_next_to_source_and_leaves_source_alone() {
        let dir = tempfile::tempdir().unwrap();
        let src = "+++\nkeywords = [\"Rust\"]\n+++\n# Foo\n\nLorem ipsum.\n";
        let p = write(dir.path(), "notes-foo.md", src);
        let out = render_with(&p, &mut ctx()).unwrap();
        assert_eq!(out.pdf, dir.path().join("notes-foo.pdf"));
        assert_eq!(out.pages, Some(1));
        assert!(out.pdf.exists());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), src);
        assert!(!dir.path().read_dir().unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".tmp")));
    }

    #[test]
    fn unused_fields_warn() {
        let dir = tempfile::tempdir().unwrap();
        let p = write(dir.path(), "notes.md", "+++\ntitel = \"x\"\n+++\nbody\n");
        let out = render_with(&p, &mut ctx()).unwrap();
        assert_eq!(out.warnings, vec![Warning::UnusedField { name: "titel".into() }]);
    }

    #[test]
    fn over_limit_keeps_previous_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let front = "+++\nname = \"F\"\ntitle = \"T\"\ncity = \"C\"\nstate = \"S\"\nemail = \"e\"\nphone = \"p\"\nlinkedin = \"l\"\ngithub = \"g\"\n+++\n";
        let p = write(dir.path(), "resume.md", &format!("{front}{}", "Lorem ipsum dolor sit amet.\n\n".repeat(140)));
        let old = dir.path().join("resume.pdf");
        std::fs::write(&old, b"old").unwrap();
        let e = render_with(&p, &mut ctx()).unwrap_err();
        assert!(matches!(e, Error::OverLimit { limit: 2, .. }), "{e}");
        assert_eq!(std::fs::read(&old).unwrap(), b"old");
    }

    #[test]
    fn unwritable_folder_is_an_error() {
        let e = write_atomically(Path::new("/nonexistent-dir/x.pdf"), b"x").unwrap_err();
        assert!(matches!(e, Error::Write { .. }));
    }

    #[test]
    fn unknown_type_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let p = write(dir.path(), "foo.md", "body\n");
        assert!(matches!(render_with(&p, &mut ctx()).unwrap_err(), Error::UnknownType { .. }));
        assert!(matches!(render(&dir.path().join("missing.md")).unwrap_err(), Error::Read { .. }));
    }

    #[test]
    fn samples_render_deterministically_small_and_fast() {
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples");
        let dir = tempfile::tempdir().unwrap();
        for name in ["resume.md", "resume-farmer.md", "cover-letter.md", "cover-letter-farmer.md", "notes.md"] {
            let src = std::fs::read(samples.join(name)).unwrap();
            let p = dir.path().join(name);
            std::fs::write(&p, &src).unwrap();
            let start = std::time::Instant::now();
            let first = render_with(&p, &mut ctx()).unwrap();
            let elapsed = start.elapsed();
            let a = std::fs::read(&first.pdf).unwrap();
            let b = {
                render_with(&p, &mut ctx()).unwrap();
                std::fs::read(&first.pdf).unwrap()
            };
            assert_eq!(a, b, "{name}: SC-004 identical output");
            assert_eq!(std::fs::read(&p).unwrap(), src, "{name}: SC-003 source unchanged");
            if name == "resume-farmer.md" {
                assert_eq!(first.pages, Some(2));
                assert!(a.len() < 100_000, "SC-005 size: {} bytes", a.len());
                // Timing is only meaningful in an optimized build (SC-005).
                if cfg!(not(debug_assertions)) {
                    assert!(elapsed.as_secs_f32() < 1.0, "SC-005 time: {elapsed:?}");
                }
            }
        }
    }

    #[test]
    fn over_limit_reports_lines_to_cut_and_keeps_pdf() {
        let sample = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/resume.md")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let p = write(dir.path(), "resume.md", &sample);
        let out = render_with(&p, &mut ctx()).unwrap();
        let before = std::fs::read(&out.pdf).unwrap();
        for extra in [1usize, 5] {
            write(dir.path(), "resume.md", &format!("{sample}{}", "| Extra: | Foo |\n".repeat(extra)));
            let e = render_with(&p, &mut ctx()).unwrap_err();
            let Error::OverLimit { lines, limit, .. } = e else { panic!("{e}") };
            assert_eq!((lines, limit), (extra, 2));
            assert_eq!(std::fs::read(&out.pdf).unwrap(), before, "previous PDF unchanged");
        }
    }

    #[test]
    fn spelling_warnings_by_line_and_user_dictionary() {
        let dir = tempfile::tempdir().unwrap();
        let p = write(dir.path(), "notes.md", "+++\n+++\nThe cat\n\nteh Kubernetes cat\n");
        let mut c = Context {
            locations: Locations { project: Some(dir.path().join(".copyholder")), user: None },
            cache: Cache::new(None),
            checker: Box::new(spell::hunspell::Hunspell::new()),
        };
        let out = render_with(&p, &mut c).unwrap();
        assert_eq!(out.warnings, vec![
            Warning::Spelling { line: 5, word: "Kubernetes".into() },
            Warning::Spelling { line: 5, word: "teh".into() },
        ]);
        std::fs::create_dir_all(dir.path().join(".copyholder")).unwrap();
        std::fs::write(dir.path().join(".copyholder/dictionary.txt"), "Kubernetes\n").unwrap();
        let out = render_with(&p, &mut c).unwrap();
        assert_eq!(out.warnings, vec![Warning::Spelling { line: 5, word: "teh".into() }]);
        assert!(out.pdf.exists(), "warnings never block rendering");
    }

    #[test]
    fn unchanged_inputs_are_up_to_date() {
        let dir = tempfile::tempdir().unwrap();
        let p = write(dir.path(), "notes.md", "Lorem ipsum.\n");
        let mut c = Context { locations: Locations::default(), cache: Cache::new(Some(dir.path().join("cache"))), checker: Box::new(AcceptAll) };
        assert_eq!(render_with(&p, &mut c).unwrap().pages, Some(1));
        let pdf = dir.path().join("notes.pdf");
        let modified = std::fs::metadata(&pdf).unwrap().modified().unwrap();
        assert_eq!(render_with(&p, &mut c).unwrap().pages, None, "up to date");
        assert_eq!(std::fs::metadata(&pdf).unwrap().modified().unwrap(), modified);

        write(dir.path(), "notes.md", "Lorem ipsum dolor.\n");
        assert_eq!(render_with(&p, &mut c).unwrap().pages, Some(1), "source changed");
        std::fs::write(&pdf, b"edited").unwrap();
        assert_eq!(render_with(&p, &mut c).unwrap().pages, Some(1), "pdf changed");
        std::fs::create_dir_all(dir.path().join(".copyholder/templates")).unwrap();
        let notes = crate::template::lookup::BUILTINS.iter().find(|(n, _)| *n == "notes").unwrap().1;
        std::fs::write(dir.path().join(".copyholder/templates/notes.toml"), notes).unwrap();
        c.locations = Locations::discover(dir.path());
        assert_eq!(render_with(&p, &mut c).unwrap().pages, Some(1), "another template resolves");
        assert_eq!(render_with(&p, &mut c).unwrap().pages, None);
        std::fs::write(dir.path().join(".copyholder/templates/notes.toml"), format!("{notes}\n# edited\n")).unwrap();
        assert_eq!(render_with(&p, &mut c).unwrap().pages, Some(1), "template changed");
    }
}
