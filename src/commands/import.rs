use std::fmt::Write as _;
use std::io::Write;
use std::path::PathBuf;

use super::Context;
use super::error::Error;
use crate::core::model::intake::{IntakeOrigin, IntakeStatus, StoredIntakeEntry};
use crate::core::report::report;
use crate::intake::apply::apply_automatically;
use crate::intake::proposal::{Draft, Proposal};
use crate::intake::review::identify;
use crate::intake::scan::scan;

/// Records the files at `paths` as an inbox, identifies each new one, and prints its proposal.
/// With `apply_top`, each identified entry, whose top candidate scores at or above
/// `intake.apply_threshold`, is applied and recorded as applied automatically, and the rest stay
/// in review.
///
/// # Errors
///
/// Returns [`Error::Config`], [`Error::Store`], or [`Error::Sources`] when the catalogue or the
/// sources cannot be opened, [`Error::Intake`] when a scan or an identification fails, and
/// [`Error::Stdout`] when writing fails.
pub async fn run(
    context: &Context,
    paths: &[PathBuf],
    apply_top: bool,
    out: &mut impl Write,
) -> Result<(), Error> {
    let intake = context.intake().await?;
    let created = scan(&intake, paths).await?;
    if created.is_empty() {
        writeln!(out, "no new files").map_err(Error::Stdout)?;
    }
    for id in created {
        let entry = identify(&intake, id).await?;
        write_entry(out, &entry)?;
        if apply_top && entry.entry.status == IntakeStatus::Identified {
            let line = match apply_automatically(&intake, id).await {
                Ok(applied) => format!("  applied {}", applied.file.unwrap_or_default()),
                Err(error) => format!("  not applied: {}", report(&error)),
            };
            writeln!(out, "{line}").map_err(Error::Stdout)?;
        }
    }
    intake.pool.close().await;
    Ok(())
}

/// Prints the entry's id and path, then its status with the top score and the draft.
fn write_entry(out: &mut impl Write, stored: &StoredIntakeEntry) -> Result<(), Error> {
    let path = match &stored.entry.origin {
        IntakeOrigin::Inbox { path, .. } => path.as_str(),
        IntakeOrigin::Capture { .. } => "",
    };
    writeln!(out, "{} {path}", stored.id.0).map_err(Error::Stdout)?;
    let status = match stored.entry.status {
        IntakeStatus::Identified => "identified",
        _ => "review",
    };
    let proposal: Option<Proposal> = stored
        .entry
        .proposal
        .clone()
        .and_then(|value| serde_json::from_value(value).ok());
    let line = match (&proposal, &stored.entry.error) {
        (Some(proposal), _) => format!(
            "  {status} {:.2} {}",
            proposal.top_score(),
            summary(&proposal.draft)
        ),
        (None, Some(error)) => format!("  {status}: {error}"),
        (None, None) => format!("  {status}"),
    };
    writeln!(out, "{line}").map_err(Error::Stdout)
}

/// The draft as `<first author> - <title> (<year>)`, without the parts it lacks.
fn summary(draft: &Draft) -> String {
    let mut text = String::new();
    if let Some(author) = draft.work.contributors.first() {
        let name = author.authorized_name.as_deref().unwrap_or(&author.name);
        text.push_str(name);
        text.push_str(" - ");
    }
    text.push_str(&draft.edition.title_proper);
    if let Some(year) = draft.edition.year {
        let _ = write!(text, " ({year})");
    }
    text
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::path;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::core::paths::Dirs;
    use crate::formats::epub::testing::{CONTAINER, package, write_epub};
    use crate::sources::Endpoints;
    use crate::sources::testing::fixture;
    use crate::store;

    #[tokio::test]
    async fn import_with_apply_files_an_identified_file() {
        let server = MockServer::start().await;
        let routes = [
            (
                "/isbn/9780195066340.json",
                "openlibrary-edition-OL1881063M.json",
            ),
            ("/works/OL3392002W.json", "openlibrary-work-OL3392002W.json"),
            (
                "/authors/OL555045A.json",
                "openlibrary-author-OL555045A.json",
            ),
        ];
        for (route, file) in routes {
            Mock::given(path(route))
                .respond_with(ResponseTemplate::new(200).set_body_string(fixture(file)))
                .mount(&server)
                .await;
        }
        let dir = tempfile::tempdir().unwrap();
        let (root, inbox) = (dir.path().join("books"), dir.path().join("inbox"));
        for folder in [&root, &inbox] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let config_path = dir.path().join("config.toml");
        std::fs::write(
            &config_path,
            format!(
                "[archive]\nroot = \"{}\"\n\n[sources]\nuser_agent_contact = \"t@example.org\"\n\
                 loc.enabled = false\nlocnames.enabled = false\nwikidata.enabled = false\n",
                root.display()
            ),
        )
        .unwrap();
        store::open(&root.join("catalog.db"), true)
            .await
            .unwrap()
            .close()
            .await;
        let context = Context {
            dirs: Dirs {
                home: dir.path().display().to_string(),
                config: dir.path().join("config"),
                data: dir.path().join("data"),
                state: dir.path().join("state"),
            },
            config_path,
            endpoints: Endpoints {
                openlibrary: server.uri(),
                ..Endpoints::default()
            },
            services: crate::checks::testing::services(),
        };
        let opf = package(
            "<dc:identifier id=\"uid\">urn:isbn:9780195066340</dc:identifier>\
             <dc:title>The Decline of the West</dc:title><dc:creator>Oswald Spengler</dc:creator>\
             <dc:date>1991</dc:date>",
            &["c.xhtml"],
        );
        write_epub(
            &inbox.join("decline.epub"),
            &[
                ("META-INF/container.xml", CONTAINER),
                ("OEBPS/content.opf", &opf),
                (
                    "OEBPS/c.xhtml",
                    "<html xmlns=\"http://www.w3.org/1999/xhtml\"/>",
                ),
            ],
        );
        let mut out = Vec::new();
        run(&context, std::slice::from_ref(&inbox), true, &mut out)
            .await
            .unwrap();
        let lines: Vec<String> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(
            lines[1],
            "  identified 1.00 Oswald Spengler - The Decline of the West (1991)"
        );
        assert!(
            lines[2].starts_with("  applied Spengler, Oswald - The Decline of the West (1991) ["),
            "{}",
            lines[2]
        );
        assert!(!inbox.join("decline.epub").exists());
    }
}
