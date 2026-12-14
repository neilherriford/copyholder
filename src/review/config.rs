//! The `[review]` config (data-model.md `ReviewConfig`), found like templates: the nearest
//! `.copyholder/config.toml`, then the user config folder.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::template::lookup::Locations;

/// The config file's name inside each lookup folder.
pub const CONFIG_FILE: &str = "config.toml";

/// Which service answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Anthropic,
    Ollama,
}

impl Provider {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::Ollama => "ollama",
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Anthropic's `output_config.effort`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    #[default]
    High,
    Xhigh,
    Max,
}

impl Effort {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }
}

/// data-model.md `ReviewConfig`. It holds the *name* of the key's environment variable, never
/// the key, so `Debug` can't leak it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewConfig {
    pub provider: Provider,
    pub model: String,
    pub api_key_env: Option<String>,
    pub effort: Effort,
    pub url: String,
    pub context: usize,
    pub max_input: usize,
    pub timeout_secs: u64,
}

#[derive(Deserialize)]
struct File {
    review: Option<Raw>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    provider: Provider,
    model: String,
    api_key_env: Option<String>,
    // Accepted only so it can be rejected with its own error (FR-004).
    api_key: Option<toml::Value>,
    #[serde(default)]
    effort: Effort,
    url: Option<String>,
    context: Option<usize>,
    max_input: Option<usize>,
    timeout_secs: Option<u64>,
}

/// An API key read from the environment. Its `Debug` and `Display` never show it.
#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(<hidden>)")
    }
}

impl ReviewConfig {
    /// Parses `text`, the contents of the config file at `path`.
    ///
    /// # Errors
    /// [`Error::KeyInConfig`], or [`Error::Config`] for anything else wrong.
    pub fn parse(path: &Path, text: &str) -> Result<Self, Error> {
        let bad = |message: String| Error::Config { path: path.to_path_buf(), message };
        // Check for a key before anything else, so no other error can echo it.
        if let Ok(value) = text.parse::<toml::Table>()
            && value.get("review").and_then(|r| r.get("api_key")).is_some()
        {
            return Err(Error::KeyInConfig { path: path.to_path_buf() });
        }
        let file: File = toml::from_str(text).map_err(|e| bad(e.message().to_string()))?;
        let raw = file.review.ok_or_else(|| bad("there is no `[review]` table".into()))?;
        if raw.api_key.is_some() {
            return Err(Error::KeyInConfig { path: path.to_path_buf() });
        }
        if raw.model.trim().is_empty() {
            return Err(bad("`model` is empty".into()));
        }
        if raw.provider == Provider::Anthropic && raw.api_key_env.as_deref().is_none_or(str::is_empty) {
            return Err(bad("anthropic needs `api_key_env`, the name of the variable holding the key".into()));
        }
        Ok(Self {
            provider: raw.provider,
            model: raw.model,
            api_key_env: raw.api_key_env,
            effort: raw.effort,
            url: raw.url.unwrap_or_else(|| "http://localhost:11434".into()).trim_end_matches('/').into(),
            context: raw.context.unwrap_or(16384),
            max_input: raw.max_input.unwrap_or(900_000),
            timeout_secs: raw.timeout_secs.unwrap_or(600),
        })
    }

    /// Loads the first `config.toml` along the lookup chain.
    ///
    /// # Errors
    /// [`Error::NoConfig`] if there is none, [`Error::Read`], or a parse error.
    pub fn load(locations: &Locations) -> Result<Self, Error> {
        let searched: Vec<PathBuf> =
            [&locations.project, &locations.user].into_iter().flatten().map(|d| d.join(CONFIG_FILE)).collect();
        let path = searched.iter().find(|p| p.is_file()).ok_or_else(|| Error::NoConfig { searched: searched.clone() })?;
        let text = std::fs::read_to_string(path).map_err(|source| Error::Read { path: path.clone(), source })?;
        Self::parse(path, &text)
    }

    /// The input limit in tokens: `context` for ollama, `max_input` for anthropic.
    #[must_use]
    pub fn input_limit(&self) -> usize {
        match self.provider {
            Provider::Anthropic => self.max_input,
            Provider::Ollama => self.context,
        }
    }

    /// Reads the key from the environment variable named by `api_key_env`, through `env` so
    /// tests needn't touch the process environment. Ollama needs no key.
    ///
    /// # Errors
    /// [`Error::KeyMissing`] if the variable is unset or empty.
    pub fn key(&self, env: &dyn Fn(&str) -> Option<String>) -> Result<Option<Key>, Error> {
        let Some(var) = self.api_key_env.as_deref().filter(|_| self.provider == Provider::Anthropic) else {
            return Ok(None);
        };
        match env(var) {
            Some(k) if !k.trim().is_empty() => Ok(Some(Key(k))),
            _ => Err(Error::KeyMissing { var: var.into() }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<ReviewConfig, Error> {
        ReviewConfig::parse(Path::new("c.toml"), text)
    }

    #[test]
    fn ollama_defaults() {
        let c = parse("[review]\nprovider = \"ollama\"\nmodel = \"qwen\"\n").unwrap();
        assert_eq!(c.provider, Provider::Ollama);
        assert_eq!(c.url, "http://localhost:11434");
        assert_eq!((c.context, c.max_input, c.timeout_secs), (16384, 900_000, 600));
        assert_eq!(c.effort, Effort::High);
        assert_eq!(c.input_limit(), 16384);
        assert_eq!(c.key(&|_| Some("x".into())).unwrap(), None, "ollama needs no key");
    }

    #[test]
    fn anthropic_reads_the_named_variable() {
        let c = parse(
            "[review]\nprovider = \"anthropic\"\nmodel = \"claude-opus-5-5\"\napi_key_env = \"MY_KEY\"\neffort = \"xhigh\"\nurl = \"http://h/\"\n",
        )
        .unwrap();
        assert_eq!(c.effort, Effort::Xhigh);
        assert_eq!(c.url, "http://h");
        assert_eq!(c.input_limit(), 900_000);
        let key = c.key(&|v| (v == "MY_KEY").then(|| "sk-secret".into())).unwrap().unwrap();
        assert_eq!(key.expose(), "sk-secret");
        assert!(!format!("{key:?} {c:?}").contains("sk-secret"), "Debug never shows the key");
        let e = c.key(&|_| None).unwrap_err();
        assert!(matches!(e, Error::KeyMissing { ref var } if var == "MY_KEY"));
        assert!(matches!(c.key(&|_| Some(" ".into())), Err(Error::KeyMissing { .. })));
    }

    #[test]
    fn a_key_in_the_file_is_its_own_error_and_is_never_echoed() {
        let e = parse("[review]\nprovider = \"anthropic\"\nmodel = \"m\"\napi_key = \"sk-secret\"\n").unwrap_err();
        assert!(matches!(e, Error::KeyInConfig { .. }));
        assert!(!format!("{e} {}", e.help()).contains("sk-secret"));
    }

    #[test]
    fn bad_configs_are_errors() {
        for text in [
            "[review]\nprovider = \"ollama\"\nmodel = \"m\"\ncolour = 1\n",
            "[review]\nprovider = \"openai\"\nmodel = \"m\"\n",
            "[review]\nprovider = \"ollama\"\nmodel = \" \"\n",
            "[review]\nprovider = \"anthropic\"\nmodel = \"m\"\n",
            "[review]\nprovider = \"ollama\"\nmodel = \"m\"\neffort = \"huge\"\n",
            "[other]\nx = 1\n",
            "not toml",
        ] {
            assert!(matches!(parse(text), Err(Error::Config { .. })), "{text}");
        }
    }

    #[test]
    fn load_follows_the_lookup_chain() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path().join("p");
        let user = root.path().join("u");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        let locs = Locations { project: Some(project.clone()), user: Some(user.clone()) };
        let e = ReviewConfig::load(&locs).unwrap_err();
        assert!(matches!(e, Error::NoConfig { ref searched } if searched.len() == 2));
        std::fs::write(user.join(CONFIG_FILE), "[review]\nprovider = \"ollama\"\nmodel = \"user\"\n").unwrap();
        assert_eq!(ReviewConfig::load(&locs).unwrap().model, "user");
        std::fs::write(project.join(CONFIG_FILE), "[review]\nprovider = \"ollama\"\nmodel = \"project\"\n").unwrap();
        assert_eq!(ReviewConfig::load(&locs).unwrap().model, "project");
        assert_eq!(Provider::Ollama.to_string(), "ollama");
        assert_eq!(Effort::Max.name(), "max");
        assert_eq!([Effort::Low, Effort::Medium].map(Effort::name), ["low", "medium"]);
    }
}
