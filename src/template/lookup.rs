//! Template lookup chain (FR-005a): nearest `.copyholder/`, then the user
//! config folder, then the built-ins (data-model.md `Template.source`).

use std::path::{Path, PathBuf};

use super::TemplateSettings;
use crate::error::Error;

const FARMER_RESUME: &str = include_str!("../../assets/templates/farmer-resume.toml");
const FARMER_COVER: &str = include_str!("../../assets/templates/farmer-cover.toml");

/// Built-in templates, compiled into the binary. The default `resume` and
/// `cover-letter` styles are the farmer designs (FR-005).
pub const BUILTINS: &[(&str, &str)] = &[
    ("cover-letter", FARMER_COVER),
    ("farmer-cover", FARMER_COVER),
    ("farmer-resume", FARMER_RESUME),
    ("notes", include_str!("../../assets/templates/notes.toml")),
    ("resume", FARMER_RESUME),
];

const PROJECT_DIR: &str = ".copyholder";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateSource {
    Project(PathBuf),
    User(PathBuf),
    Builtin,
}

/// A loaded template (data-model.md `Template`).
#[derive(Debug, Clone)]
pub struct Template {
    pub name: String,
    pub source: TemplateSource,
    pub text: String,
    pub settings: TemplateSettings,
}

/// Where templates and dictionaries are searched for.
#[derive(Debug, Clone, Default)]
pub struct Locations {
    /// The nearest `.copyholder/` folder, if any.
    pub project: Option<PathBuf>,
    /// The user's copyholder config folder.
    pub user: Option<PathBuf>,
}

impl Locations {
    /// Finds the nearest `.copyholder/` at or above `doc_dir`, and the
    /// platform config folder.
    #[must_use]
    pub fn discover(doc_dir: &Path) -> Self {
        let project = doc_dir
            .ancestors()
            .map(|d| d.join(PROJECT_DIR))
            .find(|d| d.is_dir());
        let user = directories::ProjectDirs::from("", "", "copyholder").map(|d| d.config_dir().to_path_buf());
        Self { project, user }
    }

    fn template_dirs(&self) -> Vec<(PathBuf, bool)> {
        let mut dirs = Vec::new();
        if let Some(p) = &self.project {
            dirs.push((p.join("templates"), true));
        }
        if let Some(u) = &self.user {
            dirs.push((u.join("templates"), false));
        }
        dirs
    }

    /// Every style available at any level, sorted and deduplicated.
    #[must_use]
    pub fn available_styles(&self) -> Vec<String> {
        let mut names: Vec<String> = BUILTINS.iter().map(|(n, _)| (*n).to_string()).collect();
        for (dir, _) in self.template_dirs() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "toml")
                    && let Some(stem) = path.file_stem()
                {
                    names.push(stem.to_string_lossy().into_owned());
                }
            }
        }
        names.sort();
        names.dedup();
        names
    }

    /// Loads the first template named `style` along the chain.
    ///
    /// # Errors
    /// No such style, an unreadable file, or an invalid template.
    pub fn load(&self, style: &str) -> Result<Template, Error> {
        for (dir, project) in self.template_dirs() {
            let path = dir.join(format!("{style}.toml"));
            if path.exists() {
                let text = std::fs::read_to_string(&path)
                    .map_err(|source| Error::TemplateRead { path: path.clone(), source })?;
                let settings = TemplateSettings::parse(style, &text)?;
                let source = if project { TemplateSource::Project(path) } else { TemplateSource::User(path) };
                return Ok(Template { name: style.into(), source, text, settings });
            }
        }
        let (_, text) = BUILTINS
            .iter()
            .find(|(n, _)| *n == style)
            .ok_or_else(|| Error::UnknownStyle { style: style.into(), available: self.available_styles() })?;
        let settings = TemplateSettings::parse(style, text)?;
        Ok(Template { name: style.into(), source: TemplateSource::Builtin, text: (*text).to_string(), settings })
    }

    /// User dictionary files that exist, project first.
    #[must_use]
    pub fn dictionaries(&self) -> Vec<PathBuf> {
        [&self.project, &self.user]
            .into_iter()
            .flatten()
            .map(|d| d.join("dictionary.txt"))
            .filter(|p| p.is_file())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_parses() {
        for (name, text) in BUILTINS {
            TemplateSettings::parse(name, text).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }

    #[test]
    fn builtin_is_the_fallback() {
        let t = Locations::default().load("notes").unwrap();
        assert_eq!(t.source, TemplateSource::Builtin);
        assert!(t.settings.page_limit.is_none());
    }

    #[test]
    fn unknown_style_lists_available() {
        let e = Locations::default().load("nope").unwrap_err();
        assert!(e.help().contains("farmer-resume"), "{}", e.help());
    }

    #[test]
    fn project_beats_user_beats_builtin() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("docs/.copyholder");
        let user = root.path().join("config");
        std::fs::create_dir_all(project.join("templates")).unwrap();
        std::fs::create_dir_all(user.join("templates")).unwrap();
        let notes = BUILTINS.iter().find(|(n, _)| *n == "notes").unwrap().1;
        std::fs::write(user.join("templates/notes.toml"), notes).unwrap();
        std::fs::write(user.join("templates/mine.toml"), notes).unwrap();
        let locs = Locations { project: Some(project.clone()), user: Some(user.clone()) };
        assert!(matches!(locs.load("notes").unwrap().source, TemplateSource::User(_)));
        std::fs::write(project.join("templates/notes.toml"), notes).unwrap();
        assert!(matches!(locs.load("notes").unwrap().source, TemplateSource::Project(_)));
        assert!(locs.available_styles().contains(&"mine".to_string()));

        std::fs::write(project.join("dictionary.txt"), "foo\n").unwrap();
        assert_eq!(locs.dictionaries(), vec![project.join("dictionary.txt")]);

        std::fs::write(project.join("templates/bad.toml"), "nope").unwrap();
        assert!(matches!(locs.load("bad").unwrap_err(), Error::TemplateInvalid { .. }));
    }

    #[test]
    fn discover_finds_nearest_project_folder() {
        let root = tempfile::tempdir().unwrap();
        let nested = root.path().join("a/b");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(root.path().join("a/.copyholder")).unwrap();
        let locs = Locations::discover(&nested);
        assert_eq!(locs.project, Some(root.path().join("a/.copyholder")));
    }
}
