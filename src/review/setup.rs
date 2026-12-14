//! Writing the `[review]` config at `init`: a walkthrough on a terminal, a commented template
//! otherwise.

use std::fmt::Write as _;
use std::io::{BufRead, IsTerminal, Write};
use std::time::Duration;

use serde_json::Value;

use super::provider::Transport;
use crate::error::EXAMPLE_CONFIG;

/// Asks questions; tests answer them from a script.
pub trait Prompter {
    fn is_terminal(&self) -> bool;
    /// Shows `text` (no answer needed).
    fn say(&mut self, text: &str);
    /// Asks `question`; an empty answer (or end of input) gives `default`.
    fn ask(&mut self, question: &str, default: &str) -> String;
}

/// Asks on stderr, answers from stdin.
pub struct Terminal;

impl Prompter for Terminal {
    fn is_terminal(&self) -> bool {
        std::io::stdin().is_terminal()
    }

    fn say(&mut self, text: &str) {
        eprintln!("{text}");
    }

    fn ask(&mut self, question: &str, default: &str) -> String {
        if default.is_empty() {
            eprint!("{question}: ");
        } else {
            eprint!("{question} [{default}]: ");
        }
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
        let answer = line.trim();
        if answer.is_empty() { default.to_string() } else { answer.to_string() }
    }
}

/// The config written and anything still to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    pub text: String,
    pub next: Vec<String>,
}

/// The template written when there's no terminal to ask on.
#[must_use]
pub fn template() -> Setup {
    let example = EXAMPLE_CONFIG.replace("\n  ", "\n");
    let commented = example.lines().fold(String::new(), |mut out, l| {
        let _ = writeln!(out, "# {l}");
        out
    });
    Setup {
        text: format!("# The model `copyholder review` uses. Uncomment and edit, e.g.:\n{commented}"),
        next: vec!["choose a model in .copyholder/config.toml (or run `copyholder init` again in a terminal after deleting it)".into()],
    }
}

const TRIES: usize = 3;

/// Asks until `accept` returns a value, at most three times.
fn ask_until<T>(p: &mut dyn Prompter, question: &str, default: &str, accept: impl Fn(&str) -> Result<T, String>) -> Option<T> {
    for _ in 0..TRIES {
        match accept(p.ask(question, default).trim()) {
            Ok(v) => return Some(v),
            Err(why) => p.say(&why),
        }
    }
    None
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// The models installed on an Ollama server, if it answers.
fn ollama_models(transport: &dyn Transport, url: &str) -> Option<Vec<String>> {
    let resp = transport.get(&format!("{url}/api/tags"), Duration::from_secs(5)).ok()?;
    let v: Value = serde_json::from_str(&resp.body).ok()?;
    let mut names: Vec<String> = v
        .get("models")?
        .as_array()?
        .iter()
        .filter_map(|m| m.get("name").and_then(Value::as_str).map(str::to_string))
        .collect();
    names.sort();
    Some(names)
}

fn ollama(p: &mut dyn Prompter, transport: &dyn Transport) -> Option<Setup> {
    let url = ask_until(p, "Ollama server URL", "http://localhost:11434", |a| {
        if a.starts_with("http://") || a.starts_with("https://") {
            Ok(a.trim_end_matches('/').to_string())
        } else {
            Err("the URL starts with http:// or https://".into())
        }
    })?;
    let models = ollama_models(transport, &url).unwrap_or_default();
    let default = models.first().cloned().unwrap_or_default();
    if models.is_empty() {
        p.say(&format!("no models found at {url}; is `ollama serve` running? Type a model name, e.g. from `ollama list`."));
    } else {
        let list: Vec<String> = models.iter().enumerate().map(|(i, m)| format!("  {}. {m}", i + 1)).collect();
        p.say(&format!("models on {url}:\n{}", list.join("\n")));
    }
    let model = ask_until(p, "Model (number or name)", &default, |a| {
        if let Ok(n) = a.parse::<usize>() {
            return models.get(n.wrapping_sub(1)).cloned().ok_or_else(|| format!("choose 1 to {}", models.len()));
        }
        if a.is_empty() { Err("a model name is needed".into()) } else { Ok(a.to_string()) }
    })?;
    let context = ask_until(p, "Context window to request (tokens)", "16384", |a| {
        a.parse::<usize>().ok().filter(|&n| n >= 1024).ok_or_else(|| "a number of tokens, at least 1024".to_string())
    })?;
    let mut text = format!("[review]\nprovider = \"ollama\"\nmodel = {}\n", quote(&model));
    if url != "http://localhost:11434" {
        let _ = writeln!(text, "url = {}", quote(&url));
    }
    if context != 16384 {
        let _ = writeln!(text, "context = {context}");
    }
    let mut next = Vec::new();
    if !models.contains(&model) {
        next.push(format!("ollama pull {model}"));
    }
    Some(Setup { text, next })
}

fn anthropic(p: &mut dyn Prompter, var: &dyn Fn(&str) -> Option<String>) -> Option<Setup> {
    let model = ask_until(p, "Claude model", "claude-opus-5-5", |a| {
        if a.is_empty() { Err("a model name is needed".to_string()) } else { Ok(a.to_string()) }
    })?;
    p.say("The key itself is never written to a file: copyholder reads it from an environment variable.");
    let env = ask_until(p, "Name of the environment variable holding the key", "ANTHROPIC_API_KEY", |a| {
        if a.starts_with("sk-") {
            return Err("that looks like a key; type the variable's name instead, e.g. ANTHROPIC_API_KEY".into());
        }
        if !a.is_empty() && a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !a.starts_with(|c: char| c.is_ascii_digit()) {
            Ok(a.to_string())
        } else {
            Err("a variable name: letters, digits and _".into())
        }
    })?;
    let effort = ask_until(p, "Effort (low, medium, high, xhigh, max)", "high", |a| match a {
        "low" | "medium" | "high" | "xhigh" | "max" => Ok(a.to_string()),
        _ => Err("one of low, medium, high, xhigh, max".into()),
    })?;
    let mut text = format!(
        "[review]\nprovider = \"anthropic\"\nmodel = {}\napi_key_env = {}\n",
        quote(&model),
        quote(&env)
    );
    if effort != "high" {
        let _ = writeln!(text, "effort = \"{effort}\"");
    }
    let mut next = Vec::new();
    if var(&env).is_none_or(|k| k.trim().is_empty()) {
        next.push(format!("export {env}=<your key> (it isn't set in this shell)"));
    }
    Some(Setup { text, next })
}

/// Walks through the config on a terminal; otherwise, or if the answers run out, the template.
pub fn interview(p: &mut dyn Prompter, transport: &dyn Transport, var: &dyn Fn(&str) -> Option<String>) -> Setup {
    if !p.is_terminal() {
        return template();
    }
    p.say("Set up the model `copyholder review` uses (Enter accepts the [default]).");
    let provider = ask_until(p, "Provider: ollama (local) or anthropic (Claude)", "ollama", |a| match a {
        "ollama" | "1" => Ok(true),
        "anthropic" | "claude" | "2" => Ok(false),
        _ => Err("type ollama or anthropic".into()),
    });
    let setup = match provider {
        Some(true) => ollama(p, transport),
        Some(false) => anthropic(p, var),
        None => None,
    };
    setup.unwrap_or_else(template)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::review::config::{Effort, Provider, ReviewConfig};
    use crate::review::provider::tests::{Fake, ok};

    struct Script {
        terminal: bool,
        answers: Vec<&'static str>,
        said: Vec<String>,
    }

    impl Script {
        fn new(answers: &[&'static str]) -> Self {
            Self { terminal: true, answers: answers.to_vec(), said: vec![] }
        }
    }

    impl Prompter for Script {
        fn is_terminal(&self) -> bool {
            self.terminal
        }
        fn say(&mut self, text: &str) {
            self.said.push(text.into());
        }
        fn ask(&mut self, _: &str, default: &str) -> String {
            let a = if self.answers.is_empty() { "" } else { self.answers.remove(0) };
            if a.is_empty() { default.into() } else { a.into() }
        }
    }

    fn parse(s: &Setup) -> ReviewConfig {
        ReviewConfig::parse(Path::new("c"), &s.text).unwrap()
    }

    fn tags() -> Fake {
        Fake::new(vec![ok(r#"{"models":[{"name":"qwen3.8:27b-mlx"},{"name":"llama9:8b"}]}"#)])
    }

    #[test]
    fn ollama_lists_installed_models_and_takes_defaults() {
        let t = tags();
        let mut p = Script::new(&["", "", "2", ""]);
        let s = interview(&mut p, &t, &|_| None);
        let c = parse(&s);
        assert_eq!((c.provider, c.model.as_str(), c.context), (Provider::Ollama, "qwen3.8:27b-mlx", 16384));
        assert_eq!(s.text, "[review]\nprovider = \"ollama\"\nmodel = \"qwen3.8:27b-mlx\"\n");
        assert!(s.next.is_empty());
        assert!(p.said.iter().any(|l| l.contains("1. llama9:8b") && l.contains("2. qwen3.8:27b-mlx")));
        assert_eq!(t.requests.borrow()[0].0, "http://localhost:11434/api/tags");
    }

    #[test]
    fn ollama_with_other_answers_and_retries() {
        let t = Fake::new(vec![Err("refused".into())]);
        let mut p = Script::new(&["bogus", "1", "localhost", "http://box:11434/", "", "mymodel", "12", "32768"]);
        let s = interview(&mut p, &t, &|_| None);
        let c = parse(&s);
        assert_eq!((c.url.as_str(), c.model.as_str(), c.context), ("http://box:11434", "mymodel", 32768));
        assert_eq!(s.next, ["ollama pull mymodel"]);
        assert!(p.said.iter().any(|l| l.contains("type ollama or anthropic")));
        assert!(p.said.iter().any(|l| l.contains("no models found")));
        assert!(p.said.iter().any(|l| l.contains("a model name is needed")));
        let t = tags();
        let mut p = Script::new(&["ollama", "", "7", "1", ""]);
        assert_eq!(parse(&interview(&mut p, &t, &|_| None)).model, "llama9:8b");
        assert!(p.said.iter().any(|l| l == "choose 1 to 2"));
    }

    #[test]
    fn anthropic_asks_for_the_variable_never_the_key() {
        let t = Fake::new(vec![]);
        let mut p = Script::new(&["anthropic", "", "sk-ant-secret", "MY KEY", "MY_KEY", "huge", "max"]);
        let s = interview(&mut p, &t, &|_| None);
        let c = parse(&s);
        assert_eq!((c.provider, c.model.as_str(), c.api_key_env.as_deref(), c.effort), (Provider::Anthropic, "claude-opus-5-5", Some("MY_KEY"), Effort::Max));
        assert!(!s.text.contains("sk-ant-secret"));
        assert_eq!(s.next, ["export MY_KEY=<your key> (it isn't set in this shell)"]);
        assert!(p.said.iter().any(|l| l.contains("looks like a key")));

        let mut p = Script::new(&["2", "", "", ""]);
        let s = interview(&mut p, &t, &|v| (v == "ANTHROPIC_API_KEY").then(|| "x".into()));
        assert_eq!(s.text, "[review]\nprovider = \"anthropic\"\nmodel = \"claude-opus-5-5\"\napi_key_env = \"ANTHROPIC_API_KEY\"\n");
        assert!(s.next.is_empty(), "the variable is set");
        assert_eq!(t.count(), 0, "nothing is sent to Anthropic during setup");
    }

    #[test]
    fn no_terminal_or_no_usable_answers_give_the_template() {
        let t = Fake::new(vec![]);
        let mut p = Script { terminal: false, answers: vec![], said: vec![] };
        let s = interview(&mut p, &t, &|_| None);
        assert_eq!(s, template());
        assert!(s.text.lines().all(|l| l.starts_with('#')), "nothing active until edited");
        assert!(s.text.contains("# provider = \"ollama\""));
        let mut p = Script::new(&["x", "y", "z"]);
        assert_eq!(interview(&mut p, &t, &|_| None), template());
        let mut p = Script::new(&["2", "", "1bad", "2bad", "3bad"]);
        assert_eq!(interview(&mut p, &t, &|_| None), template());
    }
}
