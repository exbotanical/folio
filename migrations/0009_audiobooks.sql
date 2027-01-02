-- An audiobook item is a folder of audio files in the archive root. Its record has no KOReader
-- partial MD5, and carries the count of its audio files and their total duration in seconds.
CREATE TABLE item_files_new (
    item_id TEXT PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
    path TEXT NOT NULL UNIQUE,
    format TEXT NOT NULL,
    byte_size INTEGER NOT NULL CHECK (byte_size >= 0),
    sha256 TEXT NOT NULL,
    partial_md5 TEXT,
    source_sha256 TEXT,
    tracks INTEGER CHECK (tracks > 0),
    duration_seconds INTEGER CHECK (duration_seconds >= 0),
    CHECK ((tracks IS NULL) = (duration_seconds IS NULL))
) STRICT;

INSERT INTO item_files_new (item_id, path, format, byte_size, sha256, partial_md5, source_sha256)
SELECT item_id, path, format, byte_size, sha256, partial_md5, source_sha256 FROM item_files;

DROP TABLE item_files;
ALTER TABLE item_files_new RENAME TO item_files;

CREATE INDEX item_files_partial_md5 ON item_files (partial_md5);
CREATE INDEX item_files_sha256 ON item_files (sha256);
CREATE INDEX item_files_format ON item_files (format);
CREATE INDEX item_files_source_sha256 ON item_files (source_sha256);

-- The Amazon Standard Identification Number, which audiobook files are often tagged with, joins
-- the identifier schemes.
CREATE TABLE edition_identifiers_new (
    edition_id INTEGER NOT NULL REFERENCES editions (id) ON DELETE CASCADE,
    scheme TEXT NOT NULL
        CHECK (scheme IN ('isbn13', 'isbn10', 'lccn', 'oclc', 'olid', 'doi', 'issn', 'asin')),
    value TEXT NOT NULL,
    PRIMARY KEY (edition_id, scheme, value)
) STRICT;

INSERT INTO edition_identifiers_new (edition_id, scheme, value)
SELECT edition_id, scheme, value FROM edition_identifiers;

DROP TABLE edition_identifiers;
ALTER TABLE edition_identifiers_new RENAME TO edition_identifiers;

CREATE INDEX edition_identifiers_value ON edition_identifiers (scheme, value);

-- The files of an inbox audiobook folder with the SHA-256 of each as last checked, which their
-- check results are kept under.
CREATE TABLE intake_files (
    entry_id INTEGER NOT NULL REFERENCES intake_entries (id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    PRIMARY KEY (entry_id, path)
) STRICT;
