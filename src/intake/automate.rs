//! The intake steps that run without a click: while `folio serve` runs, the inbox folders are
//! scanned and their new files identified (`intake.watch`), and an identified entry is filed
//! when it reaches the apply threshold (`intake.auto_apply`).

use std::time::Duration;

use tokio::sync::watch;
use tokio::time::MissedTickBehavior;

use super::apply::{Applied, apply_automatically};
use super::review::identify_pending;
use super::scan::scan;
use super::{Intake, IntakeError, entry};
use crate::core::model::intake::{IntakeId, IntakeStatus};
use crate::core::report::report;

/// The time between two scans of the inbox folders.
pub const SCAN_INTERVAL: Duration = Duration::from_secs(60);

/// Files an identified entry when `intake.auto_apply` is on, and returns what the apply filed.
/// Identification marks an entry identified only when its top candidate reaches the apply
/// threshold and its draft can be filed as it is.
///
/// # Errors
///
/// Returns [`IntakeError::NotFound`], and the errors of [`apply_automatically`].
pub async fn file_confident(intake: &Intake, id: IntakeId) -> Result<Option<Applied>, IntakeError> {
    if !intake.config.intake.auto_apply {
        return Ok(None);
    }
    if entry(intake, id).await?.entry.status != IntakeStatus::Identified {
        return Ok(None);
    }
    apply_automatically(intake, id).await.map(Some)
}

/// Identifies each pending entry of `ids` and files each one that [`file_confident`] files,
/// logging each failure and continuing with the next entry.
pub async fn identify_new(intake: &Intake, ids: &[IntakeId]) {
    for &id in ids {
        identify_one(intake, id).await;
    }
}

/// Scans the inbox folders and identifies their new files every [`SCAN_INTERVAL`], starting
/// at once, until `stopping` turns true. A round stops before its next entry, so that no apply
/// is cut off. Does nothing when `intake.watch` is off or no inbox folder is configured.
pub async fn watch(intake: &Intake, mut stopping: watch::Receiver<bool>) {
    if !intake.config.intake.watch || intake.config.intake.inbox.is_empty() {
        return;
    }
    let mut ticks = tokio::time::interval(SCAN_INTERVAL);
    ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = ticks.tick() => {}
            _ = stopping.wait_for(|stopping| *stopping) => return,
        }
        let created = match scan(intake, &intake.config.intake.inbox).await {
            Ok(created) => created,
            Err(error) => {
                let error = report(&error);
                tracing::warn!(%error, "the scan of the inbox folders failed");
                continue;
            }
        };
        for id in created {
            if *stopping.borrow() {
                return;
            }
            identify_one(intake, id).await;
        }
    }
}

async fn identify_one(intake: &Intake, id: IntakeId) {
    let settled = async {
        identify_pending(intake, id).await?;
        file_confident(intake, id).await
    };
    if let Err(error) = settled.await {
        let error = report(&error);
        tracing::warn!(entry = id.0, %error, "the automatic intake of an entry failed");
    }
}
