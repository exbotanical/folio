//! The tags of one audio file, read and written with lofty: the values that every tag format
//! maps, and the narrator and identifiers, which each format keeps in a field of its own.

use std::borrow::Cow;
use std::path::Path;
use std::time::Duration;

use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFile, TaggedFileExt};
use lofty::id3::v2::Id3v2Tag;
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst};
use lofty::ogg::tag::VorbisComments;
use lofty::picture::PictureType;
use lofty::tag::items::Timestamp;
use lofty::tag::{Accessor, ItemKey, Tag, TagExt, TagType};

use super::super::{FormatError, non_empty};

/// The namespace of the iTunes freeform atoms, which MP4 taggers keep the ISBN and ASIN in.
const ITUNES: &str = "com.apple.iTunes";

/// The values of one audio file's tags that an audiobook's metadata is read from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct TrackTags {
    pub album: Option<String>,
    pub title: Option<String>,
    pub album_artist: Option<String>,
    pub artist: Option<String>,
    pub narrator: Option<String>,
    pub composer: Option<String>,
    pub year: Option<u16>,
    pub publisher: Option<String>,
    pub genre: Option<String>,
    pub isbn: Option<String>,
    pub asin: Option<String>,
    pub duration: Duration,
}

/// The values that a write sets in every audio file of an audiobook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Written {
    pub album: String,
    /// The authors, written as the album artist and the artist.
    pub authors: Option<String>,
    pub narrators: Option<String>,
    pub year: Option<u16>,
    pub genre: String,
}

/// A field that each tag format keeps under a name of its own.
#[derive(Debug, Clone, Copy)]
enum Field {
    Narrator,
    Isbn,
    Asin,
}

impl Field {
    /// The description of the `ID3v2` `TXXX` frame, and the Vorbis comment name.
    fn name(self) -> &'static str {
        match self {
            Self::Narrator => "NARRATOR",
            Self::Isbn => "ISBN",
            Self::Asin => "ASIN",
        }
    }

    /// The MP4 atom: `©nrt` for the narrator, and iTunes freeform atoms for the identifiers.
    fn atom(self) -> AtomIdent<'static> {
        match self {
            Self::Narrator => AtomIdent::Fourcc(*b"\xa9nrt"),
            Self::Isbn | Self::Asin => AtomIdent::Freeform {
                mean: Cow::Borrowed(ITUNES),
                name: Cow::Borrowed(self.name()),
            },
        }
    }
}

/// A tag in its own format, which carries the fields that the generic tag does not map.
enum Native {
    Id3v2(Id3v2Tag),
    Mp4(Ilst),
    Vorbis(VorbisComments),
    Other(Tag),
}

impl Native {
    fn of(tag: Tag) -> Self {
        match tag.tag_type() {
            TagType::Id3v2 => Self::Id3v2(tag.into()),
            TagType::Mp4Ilst => Self::Mp4(tag.into()),
            TagType::VorbisComments => Self::Vorbis(tag.into()),
            _ => Self::Other(tag),
        }
    }

    fn get(&self, field: Field) -> Option<String> {
        let value = match self {
            Self::Id3v2(tag) => tag.get_user_text(field.name()).map(str::to_owned),
            Self::Mp4(tag) => tag.get(&field.atom()).and_then(|atom| {
                atom.data().find_map(|data| match data {
                    AtomData::UTF8(text) | AtomData::UTF16(text) => Some(text.clone()),
                    _ => None,
                })
            }),
            Self::Vorbis(tag) => tag.get(field.name()).map(str::to_owned),
            Self::Other(_) => None,
        };
        value.as_deref().and_then(non_empty)
    }

    /// Sets the field, which a format without it leaves out.
    fn set(&mut self, field: Field, value: &str) {
        match self {
            Self::Id3v2(tag) => {
                tag.insert_user_text(field.name().to_owned(), value.to_owned());
            }
            Self::Mp4(tag) => {
                tag.replace_atom(Atom::new(field.atom(), AtomData::UTF8(value.to_owned())));
            }
            Self::Vorbis(tag) => tag.insert(field.name().to_owned(), value.to_owned()),
            Self::Other(_) => {}
        }
    }

    fn save(&self, path: &Path) -> Result<(), FormatError> {
        let options = WriteOptions::default();
        match self {
            Self::Id3v2(tag) => tag.save_to_path(path, options),
            Self::Mp4(tag) => tag.save_to_path(path, options),
            Self::Vorbis(tag) => tag.save_to_path(path, options),
            Self::Other(tag) => tag.save_to_path(path, options),
        }
        .map_err(|source| FormatError::AudioTags {
            path: path.to_owned(),
            source,
        })
    }
}

/// Reads the tags and the duration of the audio file at `path`.
pub(super) fn read(path: &Path) -> Result<TrackTags, FormatError> {
    let file = open(path)?;
    let duration = file.properties().duration();
    let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) else {
        return Ok(TrackTags {
            duration,
            ..TrackTags::default()
        });
    };
    let text = |key| tag.get_string(key).and_then(non_empty);
    let native = Native::of(tag.clone());
    Ok(TrackTags {
        album: tag.album().as_deref().and_then(non_empty),
        title: tag.title().as_deref().and_then(non_empty),
        album_artist: text(ItemKey::AlbumArtist),
        artist: tag.artist().as_deref().and_then(non_empty),
        narrator: native.get(Field::Narrator),
        composer: text(ItemKey::Composer),
        year: tag.date().map(|date| date.year),
        publisher: text(ItemKey::Publisher).or_else(|| text(ItemKey::Label)),
        genre: tag.genre().as_deref().and_then(non_empty),
        isbn: native.get(Field::Isbn),
        asin: native.get(Field::Asin),
        duration,
    })
}

/// Writes `written` into the tags of the audio file at `path`, keeping its other values, such as
/// its track title and number, and its pictures.
pub(super) fn write(path: &Path, written: &Written) -> Result<(), FormatError> {
    let file = open(path)?;
    let mut tag = file
        .primary_tag()
        .cloned()
        .unwrap_or_else(|| Tag::new(file.primary_tag_type()));
    tag.set_album(written.album.clone());
    if let Some(authors) = &written.authors {
        tag.insert_text(ItemKey::AlbumArtist, authors.clone());
        tag.set_artist(authors.clone());
    }
    if let Some(year) = written.year {
        tag.set_date(Timestamp {
            year,
            ..Timestamp::default()
        });
    }
    tag.set_genre(written.genre.clone());
    let mut native = Native::of(tag);
    if let Some(narrators) = &written.narrators {
        native.set(Field::Narrator, narrators);
    }
    native.save(path)
}

/// The bytes of the front cover embedded in the audio file at `path`, else of its first picture.
pub(super) fn cover(path: &Path) -> Result<Option<Vec<u8>>, FormatError> {
    let file = open(path)?;
    let pictures: Vec<_> = file.tags().iter().flat_map(Tag::pictures).collect();
    let chosen = pictures
        .iter()
        .find(|picture| picture.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures.first());
    Ok(chosen.map(|picture| picture.data().to_vec()))
}

fn open(path: &Path) -> Result<TaggedFile, FormatError> {
    lofty::read_from_path(path).map_err(|source| FormatError::Audio {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use lofty::picture::{MimeType, Picture};

    use super::*;

    const EXTENSIONS: [&str; 8] = ["mp3", "m4a", "m4b", "aac", "flac", "ogg", "opus", "wav"];

    /// A copy of the one-second fixture in `extension`'s format, with a track title and number.
    fn track(dir: &Path, extension: &str) -> std::path::PathBuf {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("testdata/audio")
            .join(format!("track.{extension}"));
        let path = dir.join(format!("track.{extension}"));
        std::fs::copy(source, &path).unwrap();
        let file = open(&path).unwrap();
        let mut tag = Tag::new(file.primary_tag_type());
        tag.set_title("Chapter One".into());
        tag.set_track(1);
        tag.save_to_path(&path, WriteOptions::default()).unwrap();
        path
    }

    fn track_number(path: &Path) -> Option<u32> {
        open(path).unwrap().primary_tag().and_then(Accessor::track)
    }

    #[test]
    fn written_tags_read_back_in_every_tag_format_with_the_track_kept() {
        let written = Written {
            album: "The Decline of the West".into(),
            authors: Some("Oswald Spengler".into()),
            narrators: Some("Reader One; Reader Two".into()),
            year: Some(2018),
            genre: "Treatise".into(),
        };
        for extension in EXTENSIONS {
            let dir = tempfile::tempdir().unwrap();
            let path = track(dir.path(), extension);
            write(&path, &written).unwrap();
            let read = read(&path).unwrap();
            assert_eq!(
                (
                    read.album.as_deref(),
                    read.album_artist.as_deref(),
                    read.artist.as_deref(),
                    read.narrator.as_deref(),
                    read.year,
                    read.genre.as_deref(),
                    read.title.as_deref(),
                    track_number(&path),
                    read.duration > Duration::ZERO,
                ),
                (
                    Some("The Decline of the West"),
                    Some("Oswald Spengler"),
                    Some("Oswald Spengler"),
                    Some("Reader One; Reader Two"),
                    Some(2018),
                    Some("Treatise"),
                    Some("Chapter One"),
                    Some(1),
                    true,
                ),
                "{extension}"
            );
        }
    }

    #[test]
    fn the_identifiers_and_the_narrator_are_read_from_each_formats_own_field() {
        for extension in EXTENSIONS {
            let dir = tempfile::tempdir().unwrap();
            let path = track(dir.path(), extension);
            let file = open(&path).unwrap();
            let mut native = Native::of(file.primary_tag().cloned().unwrap());
            native.set(Field::Isbn, "9780307739629");
            native.set(Field::Asin, "B004KAB6Z4");
            native.save(&path).unwrap();
            let read = read(&path).unwrap();
            assert_eq!(
                (read.isbn.as_deref(), read.asin.as_deref(), read.narrator),
                (Some("9780307739629"), Some("B004KAB6Z4"), None),
                "{extension}"
            );
        }
    }

    #[test]
    fn the_composer_is_read_beside_an_absent_narrator() {
        let dir = tempfile::tempdir().unwrap();
        let path = track(dir.path(), "mp3");
        let file = open(&path).unwrap();
        let mut tag = file.primary_tag().cloned().unwrap();
        tag.insert_text(ItemKey::Composer, "A Composer".into());
        tag.save_to_path(&path, WriteOptions::default()).unwrap();
        let read = read(&path).unwrap();
        assert_eq!(
            (read.composer.as_deref(), read.narrator),
            (Some("A Composer"), None)
        );
    }

    #[test]
    fn the_front_cover_is_chosen_before_another_picture() {
        let jpeg = |marker: u8| vec![0xFF, 0xD8, 0xFF, 0xE0, marker];
        for extension in ["mp3", "m4b", "flac"] {
            let dir = tempfile::tempdir().unwrap();
            let bare = track(dir.path(), extension);
            assert_eq!(cover(&bare).unwrap(), None, "{extension}");
            let file = open(&bare).unwrap();
            let mut tag = file.primary_tag().cloned().unwrap();
            for (kind, marker) in [(PictureType::Other, 1), (PictureType::CoverFront, 2)] {
                let picture = Picture::unchecked(jpeg(marker))
                    .pic_type(kind)
                    .mime_type(MimeType::Jpeg)
                    .build();
                tag.push_picture(picture);
            }
            tag.save_to_path(&bare, WriteOptions::default()).unwrap();
            let expected = if extension == "m4b" { 1 } else { 2 };
            assert_eq!(cover(&bare).unwrap(), Some(jpeg(expected)), "{extension}");
        }
    }

    #[test]
    fn a_file_that_is_not_audio_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.mp3");
        std::fs::write(&path, "not audio").unwrap();
        assert!(matches!(read(&path), Err(FormatError::Audio { .. })));
        let written = Written {
            album: "Album".into(),
            authors: None,
            narrators: None,
            year: None,
            genre: "Audiobook".into(),
        };
        assert!(matches!(
            write(&path, &written),
            Err(FormatError::Audio { .. })
        ));
    }
}
