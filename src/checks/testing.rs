//! Stand-ins for `ClamAV` and the Trash in unit tests, which never run `ClamAV` or touch a desktop
//! Trash.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use time::OffsetDateTime;
use time::macros::format_description;

use crate::intake::Services;
use crate::process::{Output, Runner};
use crate::trash::{Trash, TrashError};

/// A `ClamAV` whose clamscan has `version` as its version line, or is missing without one, and
/// whose scans find nothing; clamd never answers.
#[derive(Debug, Clone)]
pub struct Clamav {
    pub version: Option<String>,
}

impl Clamav {
    /// A clamscan whose signatures were built now.
    pub fn fresh() -> Self {
        let format = format_description!(
            "[weekday repr:short] [month repr:short] [day padding:space] [hour]:[minute]:[second] [year]"
        );
        let built = OffsetDateTime::now_utc().format(&format).unwrap();
        Self {
            version: Some(format!("ClamAV 1.5.4/28194/{built}\n")),
        }
    }
}

impl Runner for Clamav {
    fn run(&self, program: &str, args: &[OsString]) -> io::Result<Output> {
        match (program, &self.version) {
            ("clamscan", Some(version)) if args.first().is_some_and(|arg| arg == "--version") => {
                Ok(Output {
                    status: Some(0),
                    stdout: version.clone().into_bytes(),
                    stderr: Vec::new(),
                })
            }
            ("clamscan", Some(_)) => Ok(Output {
                status: Some(0),
                ..Output::default()
            }),
            _ => Err(io::ErrorKind::NotFound.into()),
        }
    }
}

/// A Trash that moves nothing and fails.
#[derive(Debug)]
pub struct NoTrash;

impl Trash for NoTrash {
    fn trash(&self, paths: &[PathBuf]) -> Result<(), TrashError> {
        Err(TrashError {
            path: paths.first().cloned().unwrap_or_default(),
            source: "the test has no Trash".into(),
        })
    }
}

/// A clean `ClamAV` and no Trash.
pub fn services() -> Services {
    Services {
        runner: Arc::new(Clamav::fresh()),
        trash: Arc::new(NoTrash),
    }
}
