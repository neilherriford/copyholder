//! `copyholder` command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use copyholder::error::{Error, Warning};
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
    /// Create a fake sample workspace to compare reviews against.
    Sample {
        /// The folder to create it in (created if missing).
        dir: PathBuf,
    },
}

fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "copyholder")
}

fn review_command(document: &Path, yes: bool) -> ExitCode {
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
    match review::review(document, &mut env) {
        Ok(outcome) => {
            for w in &outcome.warnings {
                eprintln!("warning: {w}\n  help: add a `## NEVER USE` heading, even an empty one");
            }
            print!("{}", review::report(&outcome, document));
            ExitCode::SUCCESS
        }
        Err(e) => print_error(&e),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn warning(source: &Path, w: &Warning) -> String {
    let file = file_name(source);
    let place = w.line().map_or_else(|| file.clone(), |line| format!("{file}:{line}"));
    format!("warning: {place}: {w}\n  help: {}", w.help())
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
