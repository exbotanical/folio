-- The result of each file check, such as the malware scan, per SHA-256 of the checked content. A
-- clean or found result is final; an error is replaced by the next run of the check. A warning,
-- such as old malware signatures, goes with the run that produced the result.
CREATE TABLE file_checks (
    sha256 TEXT NOT NULL,
    name TEXT NOT NULL,
    outcome TEXT NOT NULL CHECK (outcome IN ('clean', 'found', 'error')),
    detail TEXT,
    warning TEXT,
    checked_at TEXT NOT NULL,
    PRIMARY KEY (sha256, name),
    CHECK ((outcome = 'clean') = (detail IS NULL))
) STRICT;

-- The SHA-256 of each stored capture photo, which its check results are kept under.
ALTER TABLE capture_photos ADD COLUMN sha256 TEXT;

-- The SHA-256 of the inbox file that an item's archive file was made from; writing metadata
-- changes the archive file's own SHA-256, so an identical inbox file is recognised by this one.
ALTER TABLE item_files ADD COLUMN source_sha256 TEXT;

CREATE INDEX item_files_source_sha256 ON item_files (source_sha256);
