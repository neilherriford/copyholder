//! The review prompt: built in, or overridden by `prompts/review.md` along the lookup chain.

use std::fmt::Write;
use std::path::PathBuf;

use super::sources::Sources;
use crate::error::Error;
use crate::template::lookup::Locations;

/// The built-in prompts, by name.
const BUILTIN: [(&str, &str); 3] = [
    ("review", include_str!("../../assets/prompts/review.md")),
    ("bank", include_str!("../../assets/prompts/bank.md")),
    ("fit", include_str!("../../assets/prompts/fit.md")),
];

/// The system and user messages of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub system: String,
    pub user: String,
}

/// The instructions for `name` (`review`, `bank` or `fit`): the first `prompts/<name>.md` along the
/// chain, else the built-in.
///
/// # Errors
/// [`Error::Read`] if an override exists but can't be read.
pub fn instructions(locations: &Locations, name: &str) -> Result<String, Error> {
    let file = format!("prompts/{name}.md");
    let overrides: Vec<PathBuf> = [&locations.project, &locations.user].into_iter().flatten().map(|d| d.join(&file)).collect();
    match overrides.iter().find(|p| p.is_file()) {
        Some(path) => std::fs::read_to_string(path).map_err(|source| Error::Read { path: path.clone(), source }),
        None => Ok(BUILTIN.iter().find(|(n, _)| *n == name).map(|(_, text)| (*text).to_string()).unwrap_or_default()),
    }
}

/// Builds the request from the instructions and the sources.
#[must_use]
pub fn render(instructions: &str, sources: &Sources) -> Prompt {
    let mut system = instructions.trim_end().to_string();
    system.push_str("\n\nNEVER USE:\n");
    if sources.never_use.is_empty() {
        system.push_str("(nothing listed)\n");
    }
    for n in &sources.never_use {
        let _ = writeln!(system, "- {}", n.item);
    }
    let mut user = String::new();
    for s in &sources.all {
        let _ = writeln!(user, "=== {} ({}) ===", s.path.display(), s.kind.name());
        user.push_str(&s.text);
        if !s.text.ends_with('\n') {
            user.push('\n');
        }
        user.push('\n');
    }
    Prompt { system, user }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::sources::tests::workspace;

    #[test]
    fn lists_every_source_and_the_never_use_items() {
        let root = workspace(&[
            ("bank/bullets.markdown", "# Bullets\n- Built X\n## NEVER USE\n- Kubernetes\n"),
            ("a/b/resume.markdown", "# Me"),
            ("a/b/jd.markdown", "Job\n"),
        ]);
        let s = Sources::gather(root.path(), &root.path().join("a/b/resume.markdown")).unwrap();
        let p = render(BUILTIN[0].1, &s);
        assert!(p.system.contains("Bank first"));
        assert!(p.system.ends_with("NEVER USE:\n- Kubernetes\n"));
        assert!(p.user.starts_with("=== a/b/resume.markdown (document) ===\n# Me\n\n"));
        assert!(p.user.contains("=== bank/bullets.markdown (bank) ===\n# Bullets\n"));
        assert!(p.user.contains("=== a/b/jd.markdown (job) ===\nJob\n"));

        std::fs::write(root.path().join("bank/bullets.markdown"), "- Built X\n").unwrap();
        let s = Sources::gather(root.path(), &root.path().join("a/b/resume.markdown")).unwrap();
        assert!(render("x", &s).system.ends_with("(nothing listed)\n"));
    }

    #[test]
    fn an_override_replaces_the_builtin() {
        let root = tempfile::tempdir().unwrap();
        let locs = Locations { project: Some(root.path().to_path_buf()), user: None };
        assert_eq!(instructions(&locs, "review").unwrap(), BUILTIN[0].1);
        assert_eq!(instructions(&locs, "bank").unwrap(), BUILTIN[1].1);
        std::fs::create_dir(root.path().join("prompts")).unwrap();
        std::fs::write(root.path().join("prompts/review.md"), "mine").unwrap();
        assert_eq!(instructions(&locs, "review").unwrap(), "mine");
        assert_eq!(instructions(&locs, "bank").unwrap(), BUILTIN[1].1, "each prompt has its own override");
    }
}
