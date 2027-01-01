//! The HTTP server: the UI listener with the manager app, the API, OPDS, `KOReader` sync, and
//! the archive files, and the capture listener with only the phone capture app, its two
//! endpoints, the copy fields it renders, and the read-only ISBN lookup with its kept covers. Both listeners check the Host of every request
//! and the Origin of every state-changing request.

mod api;
mod assets;
mod error;
pub(crate) mod files;
mod guard;
mod kosync;
mod opds;
mod prefix;

use std::future::{Future, IntoFuture};
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post};
use axum::{Extension, Router};
use tokio::net::TcpListener;
use tokio::sync::watch;

pub use self::api::openapi;
use self::guard::AllowedHosts;
use crate::desktop::{Launcher, XdgOpen};
use crate::intake::{Intake, automate};

/// What every handler reads.
#[derive(Clone)]
pub struct AppState {
    pub intake: Arc<Intake>,
}

/// The routes of the UI listener at `listener`, which opens files with `launcher`.
pub fn ui_router(intake: Arc<Intake>, launcher: Arc<dyn Launcher>, listener: SocketAddr) -> Router {
    let allowed = Arc::new(AllowedHosts::new(listener, &intake.config.server.hosts));
    let (api, document) = api::router().split_for_parts();
    let document = Arc::new(document);
    assets::manager()
        .merge(api)
        .route(
            "/api/openapi.json",
            get(move || {
                let document = Arc::clone(&document);
                async move { axum::Json(document.as_ref().clone()) }
            }),
        )
        .nest("/opds", opds::router())
        .nest("/kosync", kosync::router())
        .route("/files/{item}", get(files::serve))
        .route("/health", get(health))
        .layer(Extension(launcher))
        .layer(guard::cross_origin())
        .layer(from_fn_with_state(allowed, guard::require_host))
        .with_state(AppState { intake })
}

/// The routes of the capture listener at `listener`; every other path is not found.
pub fn capture_router(intake: Arc<Intake>, listener: SocketAddr) -> Router {
    let allowed = Arc::new(AllowedHosts::new(listener, &intake.config.server.hosts));
    assets::capture()
        .route(
            "/api/captures",
            post(api::captures::create).layer(DefaultBodyLimit::max(api::captures::BODY_LIMIT)),
        )
        .route("/api/owned", get(api::captures::owned))
        .route("/api/copy-fields", get(api::captures::copy_fields))
        .route("/api/isbn/{isbn}", get(api::captures::isbn))
        .route("/api/covers/{key}", get(api::captures::cover))
        .route("/health", get(health))
        .layer(guard::cross_origin())
        .layer(from_fn_with_state(allowed, guard::require_host))
        .with_state(AppState { intake })
}

/// Serves the UI and capture routers on their listeners, and watches the inbox patterns, until
/// `stop` completes, then stops accepting connections and waits for the open requests and the
/// entry that the watch identifies to finish.
///
/// # Errors
///
/// Returns the I/O error of a listener that fails.
pub async fn serve(
    intake: Arc<Intake>,
    ui: TcpListener,
    capture: TcpListener,
    stop: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let ui_router = ui_router(Arc::clone(&intake), Arc::new(XdgOpen), ui.local_addr()?);
    let capture_router = capture_router(Arc::clone(&intake), capture.local_addr()?);
    let (stopping, stopped) = watch::channel(false);
    let shutdown = |mut stopped: watch::Receiver<bool>| async move {
        let _ = stopped.wait_for(|stopping| *stopping).await;
    };
    let ui_server = axum::serve(ui, ui_router).with_graceful_shutdown(shutdown(stopped.clone()));
    let capture_server =
        axum::serve(capture, capture_router).with_graceful_shutdown(shutdown(stopped.clone()));
    let watcher = async {
        automate::watch(&intake, stopped).await;
        Ok(())
    };
    tokio::spawn(async move {
        stop.await;
        stopping.send_replace(true);
    });
    tokio::try_join!(
        ui_server.into_future(),
        capture_server.into_future(),
        watcher
    )?;
    Ok(())
}

async fn health() -> &'static str {
    "ok"
}
