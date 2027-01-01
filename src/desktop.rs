//! The desktop session of the machine that folio runs on: opening a file in the application
//! that the desktop associates with its type.

use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

/// Opens files in their default desktop application.
pub trait Launcher: Send + Sync {
    /// Starts opening the file at the absolute `path` and returns without waiting for it.
    ///
    /// # Errors
    ///
    /// Returns the I/O error of starting the opener.
    fn open(&self, path: &Path) -> io::Result<()>;
}

/// Opens files with `xdg-open`, which starts the application that the desktop associates with
/// the file's type.
#[derive(Debug, Clone, Copy, Default)]
pub struct XdgOpen;

impl Launcher for XdgOpen {
    fn open(&self, path: &Path) -> io::Result<()> {
        // A process group of its own keeps a signal to the server's group, such as the Ctrl-C of
        // a terminal, from reaching the reader.
        let mut child = Command::new("xdg-open")
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        std::thread::spawn(move || {
            if let Err(error) = child.wait() {
                tracing::warn!(%error, "waiting for xdg-open failed");
            }
        });
        Ok(())
    }
}
