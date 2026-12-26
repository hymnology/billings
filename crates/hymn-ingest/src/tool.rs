//! Running an outside program: find it, give it a time limit, keep its output.

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::error::IngestError;

/// An outside program the pipeline depends on.
#[derive(Clone, Debug)]
pub struct Tool {
    /// Its name, for messages.
    pub name: &'static str,
    /// What to run: a name on `PATH`, or a full path.
    pub program: PathBuf,
    /// How to get it, for the message when it is missing.
    pub install: &'static str,
}

/// What a program printed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ToolOutput {
    /// Standard output.
    pub stdout: String,
    /// Standard error.
    pub stderr: String,
}

impl Tool {
    /// How often a running program is checked.
    const POLL: Duration = Duration::from_millis(20);

    /// Run the program and wait for it, but no longer than `limit`. A program
    /// that takes longer is stopped.
    ///
    /// # Errors
    ///
    /// The program is missing, takes too long, or ends with a failure.
    pub fn run<S: AsRef<OsStr>>(
        &self,
        args: &[S],
        limit: Duration,
    ) -> Result<ToolOutput, IngestError> {
        let (status, output) = self.run_to_end(args, limit)?;
        if status.success() {
            return Ok(output);
        }
        let said = [output.stderr.trim(), output.stdout.trim()];
        let said = said.into_iter().find(|s| !s.is_empty()).unwrap_or("");
        Err(IngestError::ToolFailed {
            tool: self.name,
            detail: format!("{status}: {}", Self::tail(said)),
        })
    }

    /// Like [`Tool::run`], but a failure of the program itself is not an error:
    /// the caller gets its status and everything it printed.
    ///
    /// # Errors
    ///
    /// The program is missing or takes too long.
    pub fn run_to_end<S: AsRef<OsStr>>(
        &self,
        args: &[S],
        limit: Duration,
    ) -> Result<(ExitStatus, ToolOutput), IngestError> {
        let failed = |detail: String| IngestError::ToolFailed {
            tool: self.name,
            detail,
        };
        let mut child = Command::new(&self.program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => IngestError::ToolMissing {
                    tool: self.name,
                    install: self.install,
                },
                _ => failed(e.to_string()),
            })?;
        // Read both pipes while the program runs, or a full pipe would block it.
        let out = child.stdout.take().map(Self::drain);
        let err = child.stderr.take().map(Self::drain);
        let started = Instant::now();
        let status = loop {
            match child.try_wait().map_err(|e| failed(e.to_string()))? {
                Some(status) => break status,
                None if started.elapsed() >= limit => {
                    // It may have ended just now; then there is nothing to stop.
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(IngestError::ToolTimeout {
                        tool: self.name,
                        limit,
                    });
                }
                None => std::thread::sleep(Self::POLL),
            }
        };
        let text = |pipe: Option<std::thread::JoinHandle<Vec<u8>>>| {
            let bytes = pipe.and_then(|p| p.join().ok()).unwrap_or_default();
            String::from_utf8_lossy(&bytes).into_owned()
        };
        let output = ToolOutput {
            stdout: text(out),
            stderr: text(err),
        };
        Ok((status, output))
    }

    /// True when the program can be started at all.
    pub fn is_installed(&self) -> bool {
        self.installed_at().is_some()
    }

    /// Where the program is.
    pub(crate) fn installed_at(&self) -> Option<PathBuf> {
        if self.program.components().count() > 1 {
            return self.program.is_file().then(|| self.program.clone());
        }
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|dir| dir.join(&self.program))
            .find(|path| path.is_file())
    }

    /// The first of `candidates` that is installed, else the first one.
    pub(crate) fn first_installed(self, candidates: &[&Path]) -> Tool {
        candidates
            .iter()
            .map(|program| Tool {
                program: program.to_path_buf(),
                ..self.clone()
            })
            .find(Tool::is_installed)
            .unwrap_or(self)
    }

    fn drain(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            // A broken pipe only cuts the message short.
            let _ = pipe.read_to_end(&mut bytes);
            bytes
        })
    }

    /// The last lines of a long message: programs name the cause at the end.
    pub(crate) fn tail(text: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(5)..].join("\n")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    struct Fixture;

    impl Fixture {
        const LONG: Duration = Duration::from_secs(20);

        fn sh() -> Tool {
            Tool {
                name: "sh",
                program: "sh".into(),
                install: "it is always there",
            }
        }
    }

    #[test]
    fn run_keeps_both_outputs() {
        let out = Fixture::sh()
            .run(&["-c", "echo one; echo two >&2"], Fixture::LONG)
            .unwrap();
        assert_eq!((&*out.stdout, &*out.stderr), ("one\n", "two\n"));
    }

    #[test]
    fn run_does_not_block_on_a_full_pipe() {
        let out = Fixture::sh()
            .run(
                &["-c", "head -c 300000 /dev/zero | tr '\\0' x"],
                Fixture::LONG,
            )
            .unwrap();
        assert_eq!(out.stdout.len(), 300_000);
    }

    #[test]
    fn a_missing_program_says_how_to_install_it() {
        let tool = Tool {
            name: "ghost",
            program: "no-such-program-anywhere".into(),
            install: "brew install ghost",
        };
        assert!(!tool.is_installed());
        let err = tool.run(&["x"], Fixture::LONG).unwrap_err();
        assert_eq!(
            err.to_string(),
            "ghost not found (install it: brew install ghost)"
        );
    }

    #[test]
    fn a_failure_shows_the_end_of_its_message() {
        let script = "for i in 1 2 3 4 5 6 7; do echo line $i >&2; done; exit 3";
        let err = Fixture::sh()
            .run(&["-c", script], Fixture::LONG)
            .unwrap_err();
        let text = err.to_string();
        assert!(
            text.contains("line 7") && !text.contains("line 2"),
            "{text}"
        );
    }

    #[test]
    fn a_program_that_takes_too_long_is_stopped() {
        let started = Instant::now();
        let err = Fixture::sh()
            .run(&["-c", "exec sleep 30"], Duration::from_millis(100))
            .unwrap_err();
        assert!(matches!(err, IngestError::ToolTimeout { tool: "sh", .. }));
        assert!(started.elapsed() < Duration::from_secs(15));
    }

    #[test]
    fn first_installed_takes_the_first_that_exists() {
        let found =
            Fixture::sh().first_installed(&[Path::new("/no/such/file"), Path::new("/bin/sh")]);
        assert_eq!(found.program, Path::new("/bin/sh"));
        let none = Fixture::sh().first_installed(&[Path::new("/no/such/file")]);
        assert_eq!(none.program, Path::new("sh"));
    }
}
