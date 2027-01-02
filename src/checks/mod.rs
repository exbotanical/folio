//! The checks that every inbox file and capture photo passes before it is identified. Each check
//! implements [`Check`]; its results are kept per SHA-256 of the checked content.

pub mod clamav;
pub mod malware;
#[cfg(test)]
pub(crate) mod testing;

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use crate::core::config;
use crate::process::Runner;

/// What a check reports for the files it ran on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    /// What the check found in each file, in the order of the files; `None` for a file it
    /// passed.
    pub findings: Vec<Option<String>>,
    /// A condition of the run that does not block its results, such as old signatures.
    pub warning: Option<String>,
}

/// A check that reads files and reports what it finds in each.
pub trait Check: Send + Sync {
    /// The name that its results are stored under, such as `malware`.
    fn name(&self) -> &'static str;

    /// Checks each file.
    ///
    /// # Errors
    ///
    /// Returns a [`CheckError`] when the check cannot run or does not finish; no file has a
    /// result then.
    fn check(&self, files: &[PathBuf]) -> Result<Report, CheckError>;
}

/// A check that did not produce results.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    #[error("{program} is not installed")]
    Missing { program: &'static str },

    #[error("running {program}")]
    Run {
        program: &'static str,
        source: io::Error,
    },

    #[error("{program} exited with {status}: {stderr}")]
    Failed {
        program: &'static str,
        status: String,
        stderr: String,
    },

    #[error("writing the list of files to check")]
    List(#[source] io::Error),
}

/// A configured check: its name, and the check itself unless the configuration disables it.
#[derive(Clone)]
pub struct Configured {
    pub name: &'static str,
    pub check: Option<Arc<dyn Check>>,
}

/// Every check in the order they run.
#[must_use]
pub fn configured(config: &config::Checks, runner: &Arc<dyn Runner>) -> Vec<Configured> {
    let malware = config.malware.enabled.then(|| {
        let check: Arc<dyn Check> = Arc::new(malware::MalwareCheck::new(
            Arc::clone(runner),
            config.malware,
        ));
        check
    });
    vec![Configured {
        name: malware::NAME,
        check: malware,
    }]
}
