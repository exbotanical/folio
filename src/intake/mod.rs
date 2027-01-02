//! The intake workflow: scanning inboxes and recording captures, identifying each file or
//! capture into a proposal, editing the proposal, and applying or rejecting it; and the revision
//! of a filed work in the draft shape that review edits.

pub mod apply;
pub mod automate;
pub mod capture;
pub mod check;
pub mod duplicate;
pub mod evaluate;
pub mod identify;
pub mod inbox;
pub mod proposal;
pub mod review;
pub mod revise;
pub mod scan;
pub mod settle;
pub mod summary;

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use sqlx::SqlitePool;
use tokio::sync::Mutex;

use crate::checks::{self, Configured};
use crate::core::config::Config;
use crate::core::model::intake::{IntakeId, IntakeStatus, StoredIntakeEntry};
use crate::core::model::item::ItemId;
use crate::formats::{FormatError, Registry};
use crate::process::{Runner, SystemRunner};
use crate::sources::Sources;
use crate::store;
use crate::trash::{DesktopTrash, Trash, TrashError};

/// The programs that the checks run and the Trash that removed files go to.
#[derive(Debug, Clone)]
pub struct Services {
    pub runner: Arc<dyn Runner>,
    pub trash: Arc<dyn Trash>,
}

impl Services {
    /// The programs on `PATH` and the desktop Trash.
    #[must_use]
    pub fn system() -> Self {
        Self {
            runner: Arc::new(SystemRunner),
            trash: Arc::new(DesktopTrash),
        }
    }
}

/// What every intake step reads: the catalogue, the configuration, the sources, the formats,
/// the checks, and the Trash.
pub struct Intake {
    pub pool: SqlitePool,
    pub config: Config,
    pub sources: Sources,
    pub formats: Registry,
    pub trash: Arc<dyn Trash>,
    checks: Vec<Configured>,
    /// Locked by the scan that runs, so that two scans never record one file twice, with the
    /// files that earlier inbox scans found unsettled.
    scanning: Mutex<settle::Observations>,
}

impl Intake {
    #[must_use]
    pub fn new(
        pool: SqlitePool,
        config: Config,
        sources: Sources,
        formats: Registry,
        services: Services,
    ) -> Self {
        let checks = checks::configured(&config.checks, &services.runner);
        Self {
            pool,
            config,
            sources,
            formats,
            trash: services.trash,
            checks,
            scanning: Mutex::default(),
        }
    }
}

/// A failed intake step.
#[derive(Debug, thiserror::Error)]
pub enum IntakeError {
    #[error(transparent)]
    Store(#[from] store::Error),

    #[error("the intake entry {id} does not exist")]
    NotFound { id: i64 },

    #[error("the intake entry {id} is {status:?}, which this step does not accept")]
    WrongStatus { id: i64, status: IntakeStatus },

    #[error("the stored proposal of entry {id} does not decode")]
    Proposal { id: i64, source: serde_json::Error },

    #[error("the capture payload of entry {id} does not decode")]
    Payload { id: i64, source: serde_json::Error },

    #[error("{path} is not a supported format")]
    Unsupported { path: PathBuf },

    #[error("reading {path}")]
    Format { path: PathBuf, source: FormatError },

    #[error("accessing {path}")]
    Io { path: PathBuf, source: io::Error },

    #[error("the archive already has a file named {path}")]
    Exists { path: PathBuf },

    #[error("the draft is not valid: {reason}")]
    InvalidDraft { reason: String },

    #[error("the intake entry {id} is blocked: {reason}")]
    Blocked { id: i64, reason: String },

    #[error("the intake entry {id} duplicates the item {}; choose skip, replace, or keep both", item.0)]
    Duplicate { id: i64, item: ItemId },

    #[error(transparent)]
    Trash(#[from] TrashError),

    #[error("a blocking task failed")]
    Task(#[from] tokio::task::JoinError),
}

impl IntakeError {
    fn io(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }

    fn format(path: impl Into<PathBuf>) -> impl FnOnce(FormatError) -> Self {
        let path = path.into();
        move |source| Self::Format { path, source }
    }

    fn invalid(reason: impl Into<String>) -> Self {
        Self::InvalidDraft {
            reason: reason.into(),
        }
    }
}

/// The stored entry, or [`IntakeError::NotFound`].
async fn entry(intake: &Intake, id: IntakeId) -> Result<StoredIntakeEntry, IntakeError> {
    store::intake::get(&intake.pool, id)
        .await?
        .ok_or(IntakeError::NotFound { id: id.0 })
}
