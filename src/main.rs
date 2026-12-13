//! `copyholder` command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use copyholder::error::Warning;
use copyholder::render;

#[derive(Parser)]
#[command(version, about = "Render job-search markdown documents to print-ready PDFs")]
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
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn warning(source: &Path, w: &Warning) -> String {
    let file = file_name(source);
    let place = w.line().map_or_else(|| file.clone(), |line| format!("{file}:{line}"));
    format!("warning: {place}: {w}\n  help: {}", w.help())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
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
            Err(e) => {
                eprintln!("error: {e}\n  help: {}", e.help());
                ExitCode::FAILURE
            }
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
