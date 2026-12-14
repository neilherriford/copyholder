//! Progress on stderr while a review runs, so a long wait for the model is visibly a wait.

use std::io::{IsTerminal, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Where progress goes; tests record it.
pub trait Progress {
    /// A one-off note.
    fn step(&mut self, msg: &str);
    /// The start of a wait, e.g. for the model.
    fn start(&mut self, msg: &str);
    /// The end of the wait started last.
    fn finish(&mut self);
}

/// A wait in progress: its message, start, stop flag and ticker thread (on a terminal).
type Wait = (String, Instant, Arc<AtomicBool>, Option<JoinHandle<()>>);

/// Progress on stderr. On a terminal a wait shows a live seconds counter; otherwise each step
/// is one plain line.
pub struct Stderr {
    tty: bool,
    wait: Option<Wait>,
}

impl Stderr {
    #[must_use]
    pub fn new() -> Self {
        Self { tty: std::io::stderr().is_terminal(), wait: None }
    }
}

impl Default for Stderr {
    fn default() -> Self {
        Self::new()
    }
}

fn secs(d: Duration) -> String {
    format!("{}s", d.as_secs())
}

impl Progress for Stderr {
    fn step(&mut self, msg: &str) {
        eprintln!("{msg}");
    }

    fn start(&mut self, msg: &str) {
        self.finish();
        let begun = Instant::now();
        let stop = Arc::new(AtomicBool::new(false));
        let ticker = self.tty.then(|| {
            let (stop, msg) = (Arc::clone(&stop), msg.to_string());
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    eprint!("\r{msg} ({})", secs(begun.elapsed()));
                    let _ = std::io::stderr().flush();
                    std::thread::sleep(Duration::from_millis(250));
                }
            })
        });
        if !self.tty {
            eprintln!("{msg}...");
        }
        self.wait = Some((msg.to_string(), begun, stop, ticker));
    }

    fn finish(&mut self) {
        if let Some((msg, begun, stop, ticker)) = self.wait.take() {
            stop.store(true, Ordering::Relaxed);
            if let Some(t) = ticker {
                let _ = t.join();
                eprintln!("\r{msg}: done in {}", secs(begun.elapsed()));
            } else {
                eprintln!("done in {}", secs(begun.elapsed()));
            }
        }
    }
}

impl Drop for Stderr {
    fn drop(&mut self) {
        // Stop the ticker even when the wait ended in an error.
        if let Some((_, _, stop, ticker)) = self.wait.take() {
            stop.store(true, Ordering::Relaxed);
            if let Some(t) = ticker {
                let _ = t.join();
                eprintln!();
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Records progress as lines: `step:`, `start:` and `finish`.
    #[derive(Default)]
    pub(crate) struct Recorded(pub Vec<String>);

    impl Progress for Recorded {
        fn step(&mut self, msg: &str) {
            self.0.push(format!("step: {msg}"));
        }
        fn start(&mut self, msg: &str) {
            self.0.push(format!("start: {msg}"));
        }
        fn finish(&mut self) {
            self.0.push("finish".into());
        }
    }

    #[test]
    fn stderr_progress_runs_with_and_without_a_terminal() {
        for tty in [false, true] {
            let mut p = Stderr { tty, wait: None };
            p.step("a step");
            p.start("waiting");
            std::thread::sleep(Duration::from_millis(30));
            p.start("waiting again");
            p.finish();
            p.finish();
            p.start("left running");
            drop(p);
        }
        let _ = Stderr::default();
        assert_eq!(secs(Duration::from_millis(61_500)), "61s");
    }
}
