//! Audiobooks: a folder of audio files, directly in it or in disc subfolders one level down, or a
//! single `.m4b` file, which is archived as a folder that holds it. Metadata is read from and
//! written into the tags of every audio file.

mod tags;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use walkdir::WalkDir;

use self::tags::{TrackTags, Written};
use super::{
    Creator, Format, FormatError, Metadata, Sections, WriteBlock, folder, parse_identifier,
};
use crate::core::model::edition::{Identifier, IdentifierScheme};
use crate::core::model::item::AudioSummary;
use crate::core::model::role::Role;

/// The name of the format, which `item_files.format` stores.
pub const NAME: &str = "audiobook";

/// The genre written into an audiobook's tags when its work has no form.
pub const GENRE: &str = "Audiobook";

/// The lowercase extensions of the audio files that an audiobook folder holds.
pub const AUDIO_EXTENSIONS: [&str; 8] = ["mp3", "m4b", "m4a", "aac", "flac", "ogg", "opus", "wav"];

/// The separator of several names in one tag.
const NAME_SEPARATOR: char = ';';
const WRITTEN_SEPARATOR: &str = "; ";

/// The depth below an audiobook folder of the audio files in its disc subfolders.
const DISC_DEPTH: usize = 2;

pub struct Audiobook;

impl Format for Audiobook {
    fn name(&self) -> &'static str {
        NAME
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["m4b"]
    }

    /// An MPEG-4 file names its brand in an `ftyp` box at offset 4.
    fn has_magic(&self, head: &[u8]) -> bool {
        head.get(4..8) == Some(b"ftyp")
    }

    fn read(&self, path: &Path) -> Result<Metadata, FormatError> {
        let tracks = read_tracks(path)?;
        Ok(metadata(&tracks))
    }

    fn text(&self, _path: &Path, _sections: Sections) -> Result<Vec<String>, FormatError> {
        Ok(Vec::new())
    }

    fn isbn_sections(&self) -> Sections {
        Sections { first: 0, last: 0 }
    }

    fn write_block(&self, _path: &Path) -> Result<Option<WriteBlock>, FormatError> {
        Ok(None)
    }

    fn accepts_folder(&self, path: &Path) -> Result<bool, FormatError> {
        Ok(!tracks(path)?.is_empty())
    }

    fn archive_extension(&self) -> Option<&'static str> {
        None
    }

    /// Copies the folder, or a single file into a new folder, writes `metadata` into the tags of
    /// every audio file of the copy, and reads each back.
    fn stage(
        &self,
        source: &Path,
        metadata: Option<&Metadata>,
        staged: &Path,
    ) -> Result<(), FormatError> {
        let io = FormatError::io(staged);
        if fs::metadata(source)
            .map_err(FormatError::io(source))?
            .is_dir()
        {
            folder::copy(source, staged).map_err(io)?;
        } else {
            let name = source.file_name().ok_or(FormatError::Malformed {
                reason: "the audiobook file has no name",
            })?;
            fs::create_dir(staged)
                .and_then(|()| fs::copy(source, staged.join(name)))
                .map_err(io)?;
        }
        let expected = tracks(source)?.len();
        let copied = tracks(staged)?;
        let written = metadata.map(written);
        for track in &copied {
            if let Some(written) = &written {
                tags::write(track, written)?;
            }
            let read = tags::read(track)?;
            let album = written.as_ref().map(|written| written.album.as_str());
            if album.is_some_and(|album| read.album.as_deref() != Some(album)) {
                return Err(FormatError::Malformed {
                    reason: "a written tag does not read back",
                });
            }
        }
        if copied.len() == expected {
            Ok(())
        } else {
            Err(FormatError::Malformed {
                reason: "the copy lacks audio files of the audiobook",
            })
        }
    }
}

/// The audio files of the audiobook at `path`: the file itself, or the audio files directly in
/// the folder and in its subfolders one level down, such as `CD1` and `Disc 2`, in order of their
/// paths. A hidden name, which starts with `.`, is never an audio file of an audiobook.
///
/// # Errors
///
/// Returns [`FormatError::Io`] when the folder cannot be read.
pub fn tracks(path: &Path) -> Result<Vec<PathBuf>, FormatError> {
    if !fs::metadata(path).map_err(FormatError::io(path))?.is_dir() {
        return Ok(vec![path.to_owned()]);
    }
    let walk = WalkDir::new(path)
        .min_depth(1)
        .max_depth(DISC_DEPTH)
        .into_iter()
        .filter_entry(|entry| !entry.file_name().to_string_lossy().starts_with('.'));
    let mut tracks = Vec::new();
    for entry in walk {
        let entry = entry.map_err(|error| FormatError::Io {
            path: error.path().unwrap_or(path).to_owned(),
            source: error.into(),
        })?;
        if entry.file_type().is_file() && is_audio(entry.path()) {
            tracks.push(entry.into_path());
        }
    }
    tracks.sort();
    Ok(tracks)
}

/// Whether the path has the extension of an audio file that an audiobook holds.
#[must_use]
pub fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            AUDIO_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// The count of the audiobook's audio files and their total duration, rounded to the second.
///
/// # Errors
///
/// Returns [`FormatError`] when the folder or an audio file cannot be read.
pub fn summary(path: &Path) -> Result<AudioSummary, FormatError> {
    let tracks = read_tracks(path)?;
    let total: Duration = tracks.iter().map(|track| track.duration).sum();
    Ok(AudioSummary {
        tracks: u32::try_from(tracks.len()).unwrap_or(u32::MAX),
        duration_seconds: u64::try_from(total.as_millis().div_ceil(1000)).unwrap_or(u64::MAX),
    })
}

/// The bytes of the first picture embedded in the audiobook's audio files, a front cover first.
///
/// # Errors
///
/// Returns [`FormatError`] when the folder or an audio file cannot be read.
pub fn cover(path: &Path) -> Result<Option<Vec<u8>>, FormatError> {
    for track in tracks(path)? {
        if let Some(bytes) = tags::cover(&track)? {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

/// The tags of every audio file of the audiobook, in order; an audiobook without audio files is
/// malformed.
fn read_tracks(path: &Path) -> Result<Vec<TrackTags>, FormatError> {
    let tracks = tracks(path)?;
    if tracks.is_empty() {
        return Err(FormatError::Malformed {
            reason: "the audiobook has no audio files",
        });
    }
    tracks.iter().map(|track| tags::read(track)).collect()
}

/// The audiobook's metadata from the tags of its audio files, each value from the first file
/// that has it: the title from the album, else from the first file's title; the authors from the
/// album artist, else from the artist; the narrators from the narrator field, else from the
/// composer; and the year, publisher, genre, ISBN, and ASIN.
fn metadata(tracks: &[TrackTags]) -> Metadata {
    let first = |value: fn(&TrackTags) -> Option<&String>| tracks.iter().find_map(value).cloned();
    let title = first(|track| track.album.as_ref())
        .or_else(|| tracks.first().and_then(|track| track.title.clone()));
    let authors =
        first(|track| track.album_artist.as_ref()).or_else(|| first(|track| track.artist.as_ref()));
    let narrators =
        first(|track| track.narrator.as_ref()).or_else(|| first(|track| track.composer.as_ref()));
    let creators = people(authors.as_deref(), Role::Author)
        .chain(people(narrators.as_deref(), Role::Narrator))
        .collect();
    let isbn =
        first(|track| track.isbn.as_ref()).and_then(|isbn| parse_identifier(&isbn, Some("isbn")));
    let asin = first(|track| track.asin.as_ref()).map(|asin| Identifier {
        scheme: IdentifierScheme::Asin,
        value: asin,
    });
    Metadata {
        title,
        creators,
        publisher: first(|track| track.publisher.as_ref()),
        date: tracks
            .iter()
            .find_map(|track| track.year)
            .map(|year| year.to_string()),
        identifiers: isbn.into_iter().chain(asin).collect(),
        genre: first(|track| track.genre.as_ref()),
        ..Metadata::default()
    }
}

/// The people that a tag names, separated by `;`, each with `role`.
fn people(names: Option<&str>, role: Role) -> impl Iterator<Item = Creator> + '_ {
    names
        .unwrap_or_default()
        .split(NAME_SEPARATOR)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(move |name| Creator {
            name: name.to_owned(),
            role: Some(role),
            file_as: None,
        })
}

/// The values that a write sets in every audio file: the title as the album, the authors, the
/// narrators, the year, and the genre, which is "Audiobook" without one.
fn written(metadata: &Metadata) -> Written {
    let names = |role| {
        let names: Vec<&str> = metadata
            .creators
            .iter()
            .filter(|creator| creator.role == Some(role))
            .map(|creator| creator.name.as_str())
            .collect();
        (!names.is_empty()).then(|| names.join(WRITTEN_SEPARATOR))
    };
    Written {
        album: metadata.title.clone().unwrap_or_default(),
        authors: names(Role::Author),
        narrators: names(Role::Narrator),
        year: metadata
            .date
            .as_deref()
            .and_then(|date| date.get(..4))
            .and_then(|year| year.parse().ok()),
        genre: metadata.genre.clone().unwrap_or_else(|| GENRE.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::{Registry, digest};

    /// Copies the one-second fixture `track.<extension>` to `relative` below `folder`.
    fn fixture(folder: &Path, relative: &str, extension: &str) -> PathBuf {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("testdata/audio")
            .join(format!("track.{extension}"));
        let path = folder.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(source, &path).unwrap();
        path
    }

    fn relative(folder: &Path, paths: &[PathBuf]) -> Vec<String> {
        paths
            .iter()
            .map(|path| path.strip_prefix(folder).unwrap().display().to_string())
            .collect()
    }

    fn creator(name: &str, role: Role) -> Creator {
        Creator {
            name: name.into(),
            role: Some(role),
            file_as: None,
        }
    }

    #[test]
    fn the_tracks_are_the_audio_files_of_the_folder_and_its_disc_subfolders() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        for (relative, content) in [
            ("01 Intro.mp3", "a"),
            ("CD1/01.MP3", "a"),
            ("Disc 2/01.flac", "a"),
            ("Disc 2/extra/01.mp3", "a"),
            ("cover.jpg", "a"),
            (".01.mp3", "a"),
            (".cache/01.mp3", "a"),
            ("notes.txt", "a"),
        ] {
            let path = book.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let single = book.join("CD1/01.MP3");
        assert_eq!(
            (
                relative(&book, &tracks(&book).unwrap()),
                tracks(&single).unwrap(),
            ),
            (
                vec![
                    "01 Intro.mp3".to_owned(),
                    "CD1/01.MP3".to_owned(),
                    "Disc 2/01.flac".to_owned()
                ],
                vec![single.clone()],
            )
        );
    }

    #[test]
    fn a_folder_is_detected_as_an_audiobook_when_it_holds_audio_files() {
        let dir = tempfile::tempdir().unwrap();
        let registry = Registry::default();
        let cases: [(&str, &[&str], Option<&str>); 5] = [
            ("tracks", &["01.mp3", "02.mp3"], Some(NAME)),
            ("discs", &["CD1/01.opus", "CD2/01.opus"], Some(NAME)),
            ("one m4b", &["book.m4b"], Some(NAME)),
            ("deep", &["a/b/01.mp3"], None),
            ("papers", &["a.pdf", "b.txt"], None),
        ];
        for (name, files, expected) in cases {
            let folder = dir.path().join(name);
            for file in files {
                let path = folder.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, "").unwrap();
            }
            let detected = registry.detect(&folder).unwrap().map(Format::name);
            assert_eq!(detected, expected, "{name}");
        }
        let book = fixture(dir.path(), "single.m4b", "m4b");
        let m4a = fixture(dir.path(), "single.m4a", "m4a");
        assert_eq!(
            (
                registry.detect(&book).unwrap().map(Format::name),
                registry.detect(&m4a).unwrap().map(Format::name),
            ),
            (Some(NAME), None)
        );
    }

    #[test]
    fn metadata_takes_each_value_from_the_first_track_that_has_it() {
        let tagged = |change: fn(&mut TrackTags)| {
            let mut tags = TrackTags::default();
            change(&mut tags);
            tags
        };
        let full = tagged(|t| {
            t.album = Some("The Hobbit".into());
            t.title = Some("Chapter 1".into());
            t.album_artist = Some("J. R. R. Tolkien".into());
            t.artist = Some("Someone Else".into());
            t.narrator = Some("Andy Serkis".into());
            t.composer = Some("A Composer".into());
            t.year = Some(2020);
            t.publisher = Some("HarperCollins".into());
            t.genre = Some("Fantasy".into());
            t.isbn = Some("978-0-00-840826-8".into());
            t.asin = Some("B0899ZV5NZ".into());
        });
        let fallbacks = [
            tagged(|t| t.title = Some("Chapter 1".into())),
            tagged(|t| {
                t.artist = Some("Homer; Anonymous".into());
                t.composer = Some("Dan Stevens".into());
                t.isbn = Some("not an isbn".into());
            }),
        ];
        let cases: [(&[TrackTags], Metadata); 3] = [
            (
                std::slice::from_ref(&full),
                Metadata {
                    title: Some("The Hobbit".into()),
                    creators: vec![
                        creator("J. R. R. Tolkien", Role::Author),
                        creator("Andy Serkis", Role::Narrator),
                    ],
                    publisher: Some("HarperCollins".into()),
                    date: Some("2020".into()),
                    identifiers: vec![
                        Identifier {
                            scheme: IdentifierScheme::Isbn13,
                            value: "9780008408268".into(),
                        },
                        Identifier {
                            scheme: IdentifierScheme::Asin,
                            value: "B0899ZV5NZ".into(),
                        },
                    ],
                    genre: Some("Fantasy".into()),
                    ..Metadata::default()
                },
            ),
            (
                &fallbacks,
                Metadata {
                    title: Some("Chapter 1".into()),
                    creators: vec![
                        creator("Homer", Role::Author),
                        creator("Anonymous", Role::Author),
                        creator("Dan Stevens", Role::Narrator),
                    ],
                    ..Metadata::default()
                },
            ),
            (&[TrackTags::default()], Metadata::default()),
        ];
        for (tracks, expected) in cases {
            assert_eq!(metadata(tracks), expected);
        }
    }

    #[test]
    fn a_write_names_the_authors_and_narrators_and_defaults_the_genre() {
        let cases = [
            (
                Metadata {
                    title: Some("The Iliad".into()),
                    creators: vec![
                        creator("Homer", Role::Author),
                        creator("Robert Fagles", Role::Translator),
                        creator("Derek Jacobi", Role::Narrator),
                    ],
                    date: Some("1992-05-01".into()),
                    ..Metadata::default()
                },
                Written {
                    album: "The Iliad".into(),
                    authors: Some("Homer".into()),
                    narrators: Some("Derek Jacobi".into()),
                    year: Some(1992),
                    genre: GENRE.into(),
                },
            ),
            (
                Metadata {
                    title: Some("Edda".into()),
                    creators: vec![
                        creator("Snorri Sturluson", Role::Author),
                        creator("Anonymous", Role::Author),
                    ],
                    genre: Some("Poetry".into()),
                    ..Metadata::default()
                },
                Written {
                    album: "Edda".into(),
                    authors: Some("Snorri Sturluson; Anonymous".into()),
                    narrators: None,
                    year: None,
                    genre: "Poetry".into(),
                },
            ),
        ];
        for (metadata, expected) in cases {
            assert_eq!(written(&metadata), expected);
        }
    }

    #[test]
    fn staging_copies_the_folder_and_writes_every_track() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        fixture(&book, "CD1/01.mp3", "mp3");
        fixture(&book, "CD2/01.flac", "flac");
        fs::write(book.join("cover.jpg"), "jpeg").unwrap();
        let before = digest::content_sha256(&book).unwrap();
        let staged = dir.path().join("staged");
        let metadata = Metadata {
            title: Some("The Hobbit".into()),
            creators: vec![creator("J. R. R. Tolkien", Role::Author)],
            ..Metadata::default()
        };
        Audiobook.stage(&book, Some(&metadata), &staged).unwrap();
        let read = Audiobook.read(&staged).unwrap();
        let files: Vec<String> = folder::files(&staged)
            .unwrap()
            .into_iter()
            .map(|file| file.relative)
            .collect();
        assert_eq!(
            (
                read.title.as_deref(),
                read.creators,
                read.genre.as_deref(),
                files,
                digest::content_sha256(&book).unwrap() == before,
            ),
            (
                Some("The Hobbit"),
                vec![creator("J. R. R. Tolkien", Role::Author)],
                Some(GENRE),
                vec![
                    "CD1/01.mp3".to_owned(),
                    "CD2/01.flac".to_owned(),
                    "cover.jpg".to_owned()
                ],
                true,
            )
        );
    }

    #[test]
    fn staging_a_single_file_wraps_it_in_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let book = fixture(dir.path(), "The Hobbit.m4b", "m4b");
        let staged = dir.path().join("staged");
        Audiobook.stage(&book, None, &staged).unwrap();
        assert_eq!(
            (
                relative(&staged, &tracks(&staged).unwrap()),
                fs::read(staged.join("The Hobbit.m4b")).unwrap() == fs::read(&book).unwrap(),
            ),
            (vec!["The Hobbit.m4b".to_owned()], true)
        );
    }

    #[test]
    fn a_track_that_cannot_be_written_fails_the_stage_and_leaves_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        fixture(&book, "01.mp3", "mp3");
        fs::write(book.join("02.mp3"), "not audio").unwrap();
        let before = digest::content_sha256(&book).unwrap();
        let metadata = Metadata {
            title: Some("Broken".into()),
            ..Metadata::default()
        };
        let staged = dir.path().join("staged");
        assert!(matches!(
            Audiobook.stage(&book, Some(&metadata), &staged),
            Err(FormatError::Audio { .. })
        ));
        assert_eq!(digest::content_sha256(&book).unwrap(), before);
        assert!(matches!(
            Audiobook.read(&dir.path().join("missing")),
            Err(FormatError::Io { .. })
        ));
    }

    #[test]
    fn the_summary_counts_the_tracks_and_their_duration() {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book");
        fixture(&book, "01.flac", "flac");
        fixture(&book, "02.wav", "wav");
        let empty = dir.path().join("empty");
        fs::create_dir(&empty).unwrap();
        assert_eq!(
            summary(&book).unwrap(),
            AudioSummary {
                tracks: 2,
                duration_seconds: 2,
            }
        );
        assert!(matches!(
            summary(&empty),
            Err(FormatError::Malformed { .. })
        ));
    }
}
