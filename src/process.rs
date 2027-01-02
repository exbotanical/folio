//! The external programs that folio runs and waits for, behind one trait so that tests replace
//! them with recorded outputs.

use std::ffi::OsString;
use std::fmt::Debug;
use std::io;
use std::process::{Command, Stdio};

/// What a finished program returned.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Output {
    /// The exit status, or `None` when a signal ended the program.
    pub status: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Runs a program to completion and captures its output.
pub trait Runner: Debug + Send + Sync {
    /// Runs `program`, found on `PATH`, with `args` and without standard input.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of starting the program, whose kind is
    /// [`io::ErrorKind::NotFound`] when `PATH` has no such program.
    fn run(&self, program: &str, args: &[OsString]) -> io::Result<Output>;
}

/// Runs programs as child processes of folio.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[OsString]) -> io::Result<Output> {
        let output = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()?;
        Ok(Output {
            status: output.status.code(),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }
}
