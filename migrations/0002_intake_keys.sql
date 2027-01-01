-- The UUID that the phone app gives a capture, which makes a repeated upload of it a no-op, and
-- the SHA-256 of an inbox file, which makes a second copy of it a no-op.
ALTER TABLE intake_entries ADD COLUMN capture_uuid TEXT;
ALTER TABLE intake_entries ADD COLUMN sha256 TEXT;

CREATE UNIQUE INDEX intake_entries_capture_uuid ON intake_entries (capture_uuid);
CREATE INDEX intake_entries_sha256 ON intake_entries (sha256);
CREATE INDEX intake_entries_path ON intake_entries (path);
CREATE INDEX item_files_sha256 ON item_files (sha256);
