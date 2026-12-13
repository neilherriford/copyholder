//! Render records for "up to date" (FR-010; data-model.md
//! `RenderRecord.input_hash`, `RenderRecord.pdf_hash`).

use std::path::{Path, PathBuf};

/// What a successful render produced from which inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderRecord {
    /// blake3 of the source, template text, template location and tool version.
    pub input_hash: String,
    /// blake3 of the PDF that was written.
    pub pdf_hash: String,
}

/// Where render records live: one small file per source path, keyed by the
/// blake3 of its canonical path. `None` disables records.
#[derive(Debug, Clone, Default)]
pub struct Cache {
    dir: Option<PathBuf>,
}

impl Cache {
    #[must_use]
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }

    /// `$COPYHOLDER_CACHE_DIR`, else the platform cache folder.
    #[must_use]
    pub fn discover() -> Self {
        let dir = std::env::var_os("COPYHOLDER_CACHE_DIR").map(PathBuf::from).or_else(|| {
            directories::ProjectDirs::from("", "", "copyholder").map(|d| d.cache_dir().join("renders"))
        });
        Self { dir }
    }

    fn file(&self, source: &Path) -> Option<PathBuf> {
        let canonical = source.canonicalize().ok()?;
        let key = blake3::hash(canonical.to_string_lossy().as_bytes()).to_hex();
        Some(self.dir.as_ref()?.join(key.as_str()))
    }

    #[must_use]
    pub fn load(&self, source: &Path) -> Option<RenderRecord> {
        let text = std::fs::read_to_string(self.file(source)?).ok()?;
        let mut lines = text.lines();
        let input_hash = lines.next()?.to_string();
        let pdf_hash = lines.next()?.to_string();
        Some(RenderRecord { input_hash, pdf_hash })
    }

    /// Saves a record. A failure only means the next render can't be
    /// skipped, so callers may ignore it.
    ///
    /// # Errors
    /// The cache folder cannot be created or written.
    pub fn store(&self, source: &Path, record: &RenderRecord) -> std::io::Result<()> {
        let Some(file) = self.file(source) else { return Ok(()) };
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(file, format!("{}\n{}\n", record.input_hash, record.pdf_hash))
    }
}

/// The input hash for a render.
#[must_use]
pub fn input_hash(source: &[u8], template_text: &str, template_location: &str) -> String {
    let mut h = blake3::Hasher::new();
    let build = build_id();
    for part in [source, template_text.as_bytes(), template_location.as_bytes(), build.as_bytes()] {
        h.update(&(part.len() as u64).to_le_bytes());
        h.update(part);
    }
    h.finalize().to_hex().to_string()
}

/// Identifies this build of copyholder, so a rebuilt binary re-renders
/// documents whose source and template haven't changed. The version alone
/// doesn't change between development builds; the executable's size and
/// modification time do.
fn build_id() -> String {
    let exe = std::env::current_exe().and_then(std::fs::metadata);
    let stamp = exe.ok().map_or_else(String::new, |m| {
        let modified = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        format!("{}:{modified}", m.len())
    });
    format!("{} {stamp}", env!("CARGO_PKG_VERSION"))
}

/// Whether `pdf` is still the output recorded for these inputs.
#[must_use]
pub fn up_to_date(record: Option<&RenderRecord>, input_hash: &str, pdf: &Path) -> bool {
    let Some(record) = record else { return false };
    record.input_hash == input_hash
        && std::fs::read(pdf).is_ok_and(|bytes| blake3::hash(&bytes).to_hex().as_str() == record.pdf_hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_load_and_check() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::new(Some(dir.path().join("renders")));
        let src = dir.path().join("a.md");
        let pdf = dir.path().join("a.pdf");
        std::fs::write(&src, "x").unwrap();
        std::fs::write(&pdf, "pdf").unwrap();
        assert!(cache.load(&src).is_none());
        let input = input_hash(b"x", "t", "builtin");
        let record = RenderRecord { input_hash: input.clone(), pdf_hash: blake3::hash(b"pdf").to_hex().to_string() };
        cache.store(&src, &record).unwrap();
        let loaded = cache.load(&src).unwrap();
        assert_eq!(loaded, record);
        assert!(up_to_date(Some(&loaded), &input, &pdf));
        assert!(!up_to_date(Some(&loaded), &input_hash(b"y", "t", "builtin"), &pdf), "source changed");
        assert!(!up_to_date(Some(&loaded), &input_hash(b"x", "t", "project"), &pdf), "other template");
        assert_eq!(input, input_hash(b"x", "t", "builtin"), "the same build gives the same hash");
        assert!(build_id().starts_with(env!("CARGO_PKG_VERSION")));
        assert!(build_id().contains(':'), "includes the executable's size and time");
        std::fs::write(&pdf, "edited").unwrap();
        assert!(!up_to_date(Some(&loaded), &input, &pdf), "pdf changed");
        std::fs::remove_file(&pdf).unwrap();
        assert!(!up_to_date(Some(&loaded), &input, &pdf), "pdf missing");
        assert!(!up_to_date(None, &input, &pdf));
    }

    #[test]
    fn disabled_cache_stores_nothing() {
        let cache = Cache::new(None);
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.md");
        std::fs::write(&src, "x").unwrap();
        cache.store(&src, &RenderRecord { input_hash: "a".into(), pdf_hash: "b".into() }).unwrap();
        assert!(cache.load(&src).is_none());
        assert!(Cache::discover().file(&src).is_some());
    }
}
