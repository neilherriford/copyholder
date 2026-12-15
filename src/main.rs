//! `copyholder` command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use copyholder::bank;
use copyholder::error::{Error, Warning};
use copyholder::fit;
use copyholder::patch::apply::{self as patch_apply, ApplyOptions};
use copyholder::patch::{self, Answer, Clipboard, Prompt, ViewOptions};
use copyholder::render;
use copyholder::review::{self, Env, consent::Terminal, provider::Ureq};
use copyholder::workspace::{self, Report, Workspace};

#[derive(Parser)]
#[command(version, about = "Keep a job search in markdown: a bank, one folder per application, print-ready PDFs")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render a markdown document to a PDF next to it.
    Render {
        /// The markdown document to render.
        document: PathBuf,
    },
    /// Create the bank and the review config in this folder, adding only what is missing.
    /// On a terminal, it walks you through choosing the model.
    Init,
    /// Create a folder for an application, with a copy of the bank resume.
    Start {
        /// The company, e.g. "Acme, Inc." (becomes acme-inc/).
        company: String,
        /// The position, e.g. "Staff Engineer" (becomes staff-engineer/).
        position: String,
    },
    /// Ask the configured model for changes to a document, written as a patch beside it.
    Review {
        /// The markdown document to review, inside an application folder.
        document: PathBuf,
        /// Agree to send the files to the configured provider and model without asking.
        #[arg(long)]
        yes: bool,
    },
    /// Show a patch, or the difference between two files, aligned by word.
    View {
        /// Print only; do not copy the output to the clipboard.
        #[arg(long)]
        display_only: bool,
        /// Do not colorize the output.
        #[arg(long)]
        plain: bool,
        /// Omit unchanged text farther than CHARACTERS (min 5, default 15) from each change.
        #[arg(long, value_name = "CHARACTERS", num_args = 0..=1, default_missing_value = "15",
              value_parser = clap::value_parser!(u64).range(patch::render::MINIMUM_CONTEXT_CHARACTERS..))]
        context: Option<u64>,
        /// Show spaces as · and tabs as → inside changed text.
        #[arg(long)]
        show_whitespace: bool,
        /// A patch (or - for stdin), or an old and a new file to compare.
        #[arg(value_name = "FILE", num_args = 1..=2, required = true)]
        files: Vec<String>,
    },
    /// Apply a patch to the files it names: every change, or none.
    Apply {
        /// Strip N leading path components from file names in the patch.
        #[arg(short = 'p', long, value_name = "N", default_value_t = 1)]
        strip: usize,
        /// Report what would change without writing anything.
        #[arg(long, visible_alias = "dry-run")]
        check: bool,
        /// Apply the patch in reverse.
        #[arg(short = 'R', long)]
        reverse: bool,
        /// Resolve file names relative to DIR instead of the current folder.
        #[arg(short = 'C', long, value_name = "DIR")]
        directory: Option<PathBuf>,
        /// Ask about each change block; apply only those accepted.
        #[arg(short = 'i', long)]
        interactive: bool,
        /// A patch file (or - for stdin).
        patch: String,
    },
    /// Suggest a tailored document's new wording for the bank, as a patch beside it.
    Bank {
        /// The tailored markdown document, inside an application folder.
        document: PathBuf,
        /// Agree to send the candidate lines and the bank to the configured provider and model
        /// without asking.
        #[arg(long)]
        yes: bool,
    },
    /// Suggest cuts that fit a document to its page limit, as a patch.
    Fit {
        /// The markdown document to fit.
        document: PathBuf,
        /// Agree to send the document to the configured provider and model without asking.
        #[arg(long)]
        yes: bool,
    },
    /// Create a fake sample workspace to compare reviews against.
    Sample {
        /// The folder to create it in (created if missing).
        dir: PathBuf,
    },
}

fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "copyholder")
}

/// Runs `run` with the real environment, then prints its warnings and report.
fn model_command(yes: bool, run: impl FnOnce(&mut Env<'_>) -> Result<(Vec<String>, String), Error>) -> ExitCode {
    let data = std::env::var_os("COPYHOLDER_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| project_dirs().map(|d| d.data_dir().to_path_buf()));
    let Some(data) = data else {
        let source = std::io::Error::other("there is no user data folder for consent records");
        return print_error(&Error::Write { path: "consent.toml".into(), source });
    };
    let mut ask = Terminal;
    let mut progress = review::progress::Stderr::new();
    let sleep = |d: std::time::Duration| {
        eprintln!("the provider is busy; retrying in {}s", d.as_secs());
        std::thread::sleep(d);
    };
    let mut env = Env {
        transport: &Ureq,
        sleep: &sleep,
        var: &|name| std::env::var(name).ok(),
        ask: &mut ask,
        consent_store: data.join("consent.toml"),
        yes,
        user_dir: project_dirs().map(|d| d.config_dir().to_path_buf()),
        progress: &mut progress,
    };
    match run(&mut env) {
        Ok((warnings, report)) => {
            for w in &warnings {
                eprintln!("warning: {w}\n  help: add a `## NEVER USE` heading, even an empty one");
            }
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => print_error(&e),
    }
}

fn review_command(document: &Path, yes: bool) -> ExitCode {
    model_command(yes, |env| review::review(document, env).map(|o| (o.warnings.clone(), review::report(&o, document))))
}

fn bank_command(document: &Path, yes: bool) -> ExitCode {
    model_command(yes, |env| {
        let outcome = bank::bank(document, env)?;
        let cwd = std::env::current_dir().map_err(|source| Error::Read { path: ".".into(), source })?;
        let cwd = std::fs::canonicalize(&cwd).unwrap_or(cwd);
        let root = bank::relative(&cwd, &outcome.root);
        Ok((outcome.warnings.clone(), bank::report(&outcome, document, &root)))
    })
}

fn fit_command(document: &Path, yes: bool) -> ExitCode {
    model_command(yes, |env| {
        let outcome = fit::fit(document, env)?;
        for w in &outcome.warnings {
            eprintln!("warning: {w}\n  help: fix the heading in the template's [[keep_on_page]] rule, or remove the rule");
        }
        let report = fit::report(&outcome, document);
        if let Some(lines) = outcome.still_over() {
            print!("{report}");
            return Err(Error::StillOver { path: document.to_path_buf(), lines, patched: outcome.patch.is_some() });
        }
        Ok((Vec::new(), report))
    })
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn warning(source: &Path, w: &Warning) -> String {
    let file = file_name(source);
    let place = w.line().map_or_else(|| file.clone(), |line| format!("{file}:{line}"));
    format!("warning: {place}: {w}\n  help: {}", w.help())
}

/// macOS's clipboard.
struct Pbcopy;

impl Clipboard for Pbcopy {
    fn copy(&self, text: &str) -> std::io::Result<()> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("pbcopy").stdin(Stdio::piped()).spawn()?;
        child.stdin.take().ok_or_else(|| std::io::Error::other("no stdin"))?.write_all(text.as_bytes())?;
        if child.wait()?.success() { Ok(()) } else { Err(std::io::Error::other("pbcopy failed")) }
    }
}

/// Color only on a terminal or with `CLICOLOR_FORCE`, never with `--plain` (research R8).
fn wants_color(plain: bool, is_terminal: bool, color_forced: bool) -> bool {
    !plain && (is_terminal || color_forced)
}

fn view_command(files: &[String], options: &ViewOptions, display_only: bool) -> ExitCode {
    let shown = match files {
        [patch_file] => patch::read_input(patch_file).map(|p| (patch::view_patch(&p, options), patch::plain_patch(&p, options))),
        [old, new] => patch::read_input(old).and_then(|o| {
            patch::read_input(new).map(|n| (patch::view_files(&o, &n, options), patch::plain_files(&o, &n, options)))
        }),
        _ => unreachable!("clap allows one or two files"),
    };
    match shown {
        Ok((out, plain)) => {
            use std::io::Write;
            // A closed pipe (`| head`) is not an error worth reporting.
            let _ = std::io::stdout().lock().write_all(out.as_bytes());
            if !display_only && let Some(note) = patch::copy_output(&plain, &Pbcopy) {
                eprintln!("{note}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => print_error(&e),
    }
}

/// Asks `apply -i`'s questions on stderr and reads the answers from stdin.
struct TerminalPrompt;

impl Prompt for TerminalPrompt {
    fn is_terminal(&self) -> bool {
        use std::io::IsTerminal;
        std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
    }

    fn ask(&mut self, shown: &str) -> Answer {
        eprint!("{shown}");
        loop {
            eprint!("apply this change? [y,n,q] ");
            let mut line = String::new();
            match std::io::stdin().read_line(&mut line) {
                Ok(0) | Err(_) => return Answer::Quit,
                Ok(_) => {}
            }
            match parse_answer(&line) {
                Some(answer) => return answer,
                None => eprintln!("answer y (apply), n (skip) or q (skip the rest)"),
            }
        }
    }
}

fn parse_answer(line: &str) -> Option<Answer> {
    match line.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Some(Answer::Yes),
        "n" | "no" => Some(Answer::No),
        "q" | "quit" => Some(Answer::Quit),
        _ => None,
    }
}

fn apply_command(patch_path: &str, options: &ApplyOptions, interactive: bool) -> ExitCode {
    if interactive && patch_path == "-" {
        return print_error(&Error::InteractiveStdin);
    }
    let result = patch::read_input(patch_path).and_then(|text| {
        if interactive {
            use std::io::IsTerminal;
            let view = ViewOptions { color: std::io::stderr().is_terminal(), ..ViewOptions::default() };
            patch::apply_interactive(&text, patch_path, options, &view, &mut TerminalPrompt)
        } else {
            patch_apply::apply(&text, patch_path, options).map(Some)
        }
    });
    match result {
        Ok(Some(steps)) => {
            for step in &steps {
                println!("{}", patch_apply::describe(step, options.check));
            }
            ExitCode::SUCCESS
        }
        Ok(None) => {
            println!("no changes accepted");
            ExitCode::SUCCESS
        }
        Err(e) => print_error(&e),
    }
}

fn print_error(e: &Error) -> ExitCode {
    if let Error::Create { created, .. } = e
        && !created.is_empty()
    {
        let mut report = Report::new(Path::new("."));
        report.created.clone_from(created);
        print!("{report}");
    }
    eprintln!("error: {e}\n  help: {}", e.help());
    ExitCode::FAILURE
}

fn workspace_command(run: impl FnOnce(&Workspace) -> Result<Report, Error>) -> ExitCode {
    let cwd = match std::env::current_dir() {
        Ok(cwd) => cwd,
        Err(source) => return print_error(&Error::Read { path: ".".into(), source }),
    };
    match run(&Workspace::discover(&cwd)) {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => print_error(&e),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Init => workspace_command(|ws| {
            let mut prompter = review::setup::Terminal;
            workspace::init(ws, &mut || review::setup::interview(&mut prompter, &Ureq, &|name| std::env::var(name).ok()))
        }),
        Command::Start { company, position } => workspace_command(|ws| workspace::start(ws, &company, &position)),
        Command::Review { document, yes } => review_command(&document, yes),
        Command::Bank { document, yes } => bank_command(&document, yes),
        Command::Fit { document, yes } => fit_command(&document, yes),
        Command::View { display_only, plain, context, show_whitespace, files } => {
            use std::io::IsTerminal;
            let forced = std::env::var_os("CLICOLOR_FORCE").is_some_and(|v| v != "0");
            let color = wants_color(plain, std::io::stdout().is_terminal(), forced)
                && colored::control::SHOULD_COLORIZE.should_colorize();
            view_command(&files, &ViewOptions { context, show_whitespace, color }, display_only)
        }
        Command::Apply { strip, check, reverse, directory, interactive, patch } => {
            apply_command(&patch, &ApplyOptions { strip, check, reverse, directory }, interactive)
        }
        Command::Sample { dir } => workspace_command(|_| workspace::sample(&dir)),
        Command::Render { document } => match render::render(&document) {
            Ok(outcome) => {
                for w in &outcome.warnings {
                    eprintln!("{}", warning(&document, w));
                }
                let name = file_name(&outcome.pdf);
                match outcome.pages {
                    Some(n) => println!("wrote {name} ({n} page{})", if n == 1 { "" } else { "s" }),
                    None => println!("{name} is up to date"),
                }
                ExitCode::SUCCESS
            }
            Err(e) => print_error(&e),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_y_n_or_q() {
        assert_eq!(parse_answer("y\n"), Some(Answer::Yes));
        assert_eq!(parse_answer(" No "), Some(Answer::No));
        assert_eq!(parse_answer("q"), Some(Answer::Quit));
        assert_eq!(parse_answer("maybe"), None);
    }

    #[test]
    fn bare_context_means_the_default() {
        let cli = Cli::try_parse_from(["copyholder", "view", "x.patch", "--context"]).unwrap();
        let Command::View { context, .. } = cli.command else { panic!() };
        assert_eq!(context, Some(patch::render::DEFAULT_CONTEXT_CHARACTERS));
    }

    #[test]
    fn color_needs_a_terminal_or_force_and_never_plain() {
        assert!(wants_color(false, true, false));
        assert!(wants_color(false, false, true));
        assert!(!wants_color(false, false, false));
        assert!(!wants_color(true, true, true));
    }

    #[test]
    fn warning_format_matches_contract() {
        let w = Warning::Spelling { line: 4, word: "teh".into() };
        assert_eq!(
            warning(Path::new("docs/resume.md"), &w),
            "warning: resume.md:4: unknown word \"teh\"\n  help: fix the spelling, or add the word to .copyholder/dictionary.txt"
        );
        let w = Warning::UnusedField { name: "x".into() };
        assert!(warning(Path::new("a.md"), &w).starts_with("warning: a.md: front matter"));
    }
}
