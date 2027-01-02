use std::future::Future;
use std::io::Write;
use std::net::SocketAddr;
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

use super::Context;
use super::error::Error;
use crate::interfaces::web;

/// Serves the UI and capture listeners at their configured addresses until SIGTERM or SIGINT;
/// `port` replaces the port of the UI listener's address.
///
/// # Errors
///
/// Returns the errors of [`Context::intake`], [`Error::Bind`] when an address cannot be bound,
/// and [`Error::Serve`] when a listener fails.
pub async fn run(context: &Context, port: Option<u16>, out: &mut impl Write) -> Result<(), Error> {
    let mut terminate = signal(SignalKind::terminate()).map_err(Error::Serve)?;
    let mut interrupt = signal(SignalKind::interrupt()).map_err(Error::Serve)?;
    let stop = async move {
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
    };
    serve_until(context, port, out, stop).await
}

/// Serves until `stop` completes, after printing the address of each listener.
async fn serve_until(
    context: &Context,
    port: Option<u16>,
    out: &mut impl Write,
    stop: impl Future<Output = ()> + Send + 'static,
) -> Result<(), Error> {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .try_init();
    let intake = Arc::new(context.intake().await?);
    let configured = intake.config.server.ui;
    let ui = bind(port.map_or(configured, |port| SocketAddr::new(configured.ip(), port))).await?;
    let capture = bind(intake.config.server.capture).await?;
    for (name, listener) in [("ui", &ui), ("capture", &capture)] {
        let addr = listener.local_addr().map_err(Error::Serve)?;
        writeln!(out, "{name} http://{addr}").map_err(Error::Stdout)?;
    }
    out.flush().map_err(Error::Stdout)?;
    web::serve(intake, ui, capture, stop)
        .await
        .map_err(Error::Serve)
}

async fn bind(addr: SocketAddr) -> Result<TcpListener, Error> {
    TcpListener::bind(addr)
        .await
        .map_err(|source| Error::Bind { addr, source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::Dirs;
    use crate::store;

    async fn context(dir: &std::path::Path, ui: &str) -> Context {
        let root = dir.join("books");
        std::fs::create_dir_all(&root).unwrap();
        let config = dir.join("config.toml");
        std::fs::write(
            &config,
            format!(
                "[archive]\nroot = \"{}\"\n\n[server]\nui = \"{ui}\"\ncapture = \"127.0.0.1:0\"\n",
                root.display()
            ),
        )
        .unwrap();
        store::open(&root.join("catalog.db"), true)
            .await
            .unwrap()
            .close()
            .await;
        let path = dir.display().to_string();
        Context {
            dirs: Dirs {
                home: path.clone(),
                config: dir.join("config"),
                data: dir.join("data"),
                state: dir.join("state"),
            },
            config_path: config,
            endpoints: crate::sources::Endpoints::default(),
            services: crate::checks::testing::services(),
        }
    }

    #[tokio::test]
    async fn serve_prints_each_listener_and_stops_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let context = context(dir.path(), "127.0.0.1:0").await;
        let mut out = Vec::new();
        serve_until(&context, None, &mut out, async {})
            .await
            .unwrap();
        let names: Vec<String> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|line| {
                let (name, url) = line.split_once(' ').unwrap();
                assert!(url.starts_with("http://127.0.0.1:"), "{line}");
                name.to_owned()
            })
            .collect();
        assert_eq!(names, ["ui", "capture"]);
    }

    #[tokio::test]
    async fn an_address_in_use_is_a_bind_error() {
        let dir = tempfile::tempdir().unwrap();
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let context = context(dir.path(), &taken.local_addr().unwrap().to_string()).await;
        let result = serve_until(&context, None, &mut Vec::new(), async {}).await;
        assert!(matches!(result, Err(Error::Bind { .. })));
    }

    #[tokio::test]
    async fn the_port_replaces_the_configured_port_of_the_ui_listener() {
        let dir = tempfile::tempdir().unwrap();
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let context = context(dir.path(), &taken.local_addr().unwrap().to_string()).await;
        let mut out = Vec::new();
        serve_until(&context, Some(port), &mut out, async {})
            .await
            .unwrap();
        let first = String::from_utf8(out)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .to_owned();
        assert_eq!(first, format!("ui http://127.0.0.1:{port}"));
    }
}
