//! The content digests recorded for a file item: SHA-256 of the whole file or of a folder's
//! files, and the partial MD5 that `KOReader` identifies a document by; and the MD5 key that
//! `KOReader` sends for a sync password.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use md5::Md5;
use sha2::{Digest, Sha256};

use super::folder::{self, FolderFile};

const READ_BUFFER: usize = 64 * 1024;

/// The size of each sample and the base of the sample offsets in `util.partialMD5`.
const SAMPLE: u32 = 1024;

/// The sample indexes of `util.partialMD5`, `for i = -1, 10`.
const SAMPLE_INDEXES: std::ops::RangeInclusive<i32> = -1..=10;

/// Returns the lowercase hexadecimal SHA-256 of the file.
///
/// # Errors
///
/// Returns the I/O error when the file cannot be read.
pub fn sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; READ_BUFFER];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Returns the SHA-256 of the file at `path`, or of the folder at `path` as [`listing_sha256`]
/// computes it from its files.
///
/// # Errors
///
/// Returns the I/O error when the file or a file of the folder cannot be read.
pub fn content_sha256(path: &Path) -> io::Result<String> {
    if std::fs::metadata(path)?.is_dir() {
        Ok(listing_sha256(&listing(&folder::files(path)?)?))
    } else {
        sha256(path)
    }
}

/// The relative path and the SHA-256 of each of a folder's files, in their order.
///
/// # Errors
///
/// Returns the I/O error when a file cannot be read.
pub fn listing(files: &[FolderFile]) -> io::Result<Vec<(String, String)>> {
    files
        .iter()
        .map(|file| Ok((file.relative.clone(), sha256(&file.path)?)))
        .collect()
}

/// The SHA-256 of a folder from the relative paths and SHA-256s of its files: the digest of
/// each path and digest in path order, each followed by a NUL byte.
#[must_use]
pub fn listing_sha256(listing: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = listing.iter().collect();
    sorted.sort();
    let mut hasher = Sha256::new();
    for (relative, digest) in sorted {
        for part in [relative, digest] {
            hasher.update(part.as_bytes());
            hasher.update([0]);
        }
    }
    hex(&hasher.finalize())
}

/// Returns the lowercase hexadecimal SHA-256 of `bytes`.
#[must_use]
pub fn sha256_of(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Returns `KOReader`'s partial MD5 of the file: the MD5 of the 1,024-byte samples read at
/// offsets `1024 << (2 * i)` for i from −1 to 10, stopping at the first offset at or past the
/// end of the file. The shift is `LuaJIT`'s `bit.lshift`, which keeps the lower 5 bits of the
/// count and the lower 32 bits of the result, so the sample for i = −1 starts at offset 0.
///
/// # Errors
///
/// Returns the I/O error when the file cannot be read.
pub fn partial_md5(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Md5::new();
    let mut sample = Vec::with_capacity(SAMPLE as usize);
    for index in SAMPLE_INDEXES {
        file.seek(SeekFrom::Start(u64::from(lua_lshift(SAMPLE, 2 * index))))?;
        sample.clear();
        (&mut file)
            .take(u64::from(SAMPLE))
            .read_to_end(&mut sample)?;
        if sample.is_empty() {
            break;
        }
        hasher.update(&sample);
    }
    Ok(hex(&hasher.finalize()))
}

/// Returns the lowercase hexadecimal MD5 of `password`, the key that `KOReader`'s sync plugin
/// derives from a password and sends in place of it.
#[must_use]
pub fn kosync_key(password: &str) -> String {
    hex(&Md5::digest(password.as_bytes()))
}

/// `LuaJIT`'s `bit.lshift` on an unsigned value.
fn lua_lshift(value: u32, count: i32) -> u32 {
    value.wrapping_shl(count.cast_unsigned() & 31)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of `length` bytes whose byte at offset n is n mod 251, so that every sample
    /// differs from the others.
    fn patterned(dir: &Path, length: usize) -> std::path::PathBuf {
        let path = dir.join(format!("{length}.bin"));
        let bytes: Vec<u8> = (0..length)
            .map(|offset| u8::try_from(offset % 251).unwrap())
            .collect();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn the_shift_follows_luajit() {
        let offsets: Vec<u32> = SAMPLE_INDEXES
            .map(|index| lua_lshift(SAMPLE, 2 * index))
            .collect();
        assert_eq!(
            offsets,
            [
                0,
                1024,
                4096,
                16_384,
                65_536,
                262_144,
                1_048_576,
                4_194_304,
                16_777_216,
                67_108_864,
                268_435_456,
                1_073_741_824,
            ]
        );
    }

    // The expected digests are the MD5 of the samples that the definition selects, computed
    // independently: an empty file has no sample; a 100-byte file has bytes 0..100; a
    // 5,000-byte file has bytes 0..1024, 1024..2048, and 4096..5000; a 300,000-byte file has
    // the samples at 0, 1024, 4096, 16384, 65536, and 262144.
    #[test]
    fn partial_md5_hashes_the_samples_before_the_end_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [
            (0, "d41d8cd98f00b204e9800998ecf8427e"),
            (100, "7acedd1a84a4cfcb6e7a16003242945e"),
            (5_000, "e77dcca7f22a949ae8492c260ca19f32"),
            (300_000, "c43e7af7c64be64ff8765e78ee771294"),
        ];
        for (length, expected) in cases {
            let path = patterned(dir.path(), length);
            assert_eq!(partial_md5(&path).unwrap(), expected, "{length}");
        }
    }

    #[test]
    fn sha256_hashes_the_whole_file() {
        let dir = tempfile::tempdir().unwrap();
        let cases = [
            (
                0,
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                300_000,
                "3c65ea93424a9c362fec0e3a69ea36031e8a358441479dd665cc6110eabe7b08",
            ),
        ];
        for (length, expected) in cases {
            let path = patterned(dir.path(), length);
            assert_eq!(sha256(&path).unwrap(), expected, "{length}");
        }
    }

    #[test]
    fn the_kosync_key_is_the_md5_of_the_password() {
        let cases = [
            ("", "d41d8cd98f00b204e9800998ecf8427e"),
            ("password", "5f4dcc3b5aa765d61d8327deb882cf99"),
        ];
        for (password, expected) in cases {
            assert_eq!(kosync_key(password), expected, "{password}");
        }
    }

    #[test]
    fn a_folder_digest_covers_each_relative_path_and_content_in_path_order() {
        let dir = tempfile::tempdir().unwrap();
        let book = |name: &str, files: &[(&str, &str)]| {
            let folder = dir.path().join(name);
            for (relative, content) in files {
                let path = folder.join(relative);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, content).unwrap();
            }
            content_sha256(&folder).unwrap()
        };
        let original = book("a", &[("01.mp3", "one"), ("CD2/01.mp3", "two")]);
        let cases = [
            (
                "same files",
                book("b", &[("CD2/01.mp3", "two"), ("01.mp3", "one")]),
                true,
            ),
            (
                "renamed file",
                book("c", &[("01.mp3", "one"), ("CD2/02.mp3", "two")]),
                false,
            ),
            (
                "changed content",
                book("d", &[("01.mp3", "one"), ("CD2/01.mp3", "2")]),
                false,
            ),
            (
                "moved separator",
                book("e", &[("01.mp3o", "ne"), ("CD2/01.mp3", "two")]),
                false,
            ),
        ];
        for (name, digest, equal) in cases {
            assert_eq!(digest == original, equal, "{name}");
        }
        let file = dir.path().join("single.mp3");
        std::fs::write(&file, "one").unwrap();
        assert_eq!(content_sha256(&file).unwrap(), sha256(&file).unwrap());
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        assert!(sha256(&missing).is_err());
        assert!(partial_md5(&missing).is_err());
        assert!(content_sha256(&missing).is_err());
    }
}
