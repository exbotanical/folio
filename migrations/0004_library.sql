-- A work's reading status with the dates it was started and finished, written YYYY-MM-DD. A date
-- needs a status, and a work is finished no earlier than it was started.
ALTER TABLE works ADD COLUMN reading_status TEXT
    CHECK (reading_status IN ('want', 'reading', 'read', 'abandoned'));
ALTER TABLE works ADD COLUMN reading_started TEXT
    CHECK (
        reading_started IS NULL
        OR (reading_status IS NOT NULL AND date(reading_started) IS reading_started)
    );
ALTER TABLE works ADD COLUMN reading_finished TEXT
    CHECK (
        reading_finished IS NULL
        OR (
            reading_status IS NOT NULL
            AND date(reading_finished) IS reading_finished
            AND (reading_started IS NULL OR reading_finished >= reading_started)
        )
    );

CREATE INDEX works_reading_status ON works (reading_status);
CREATE INDEX works_form ON works (form);
CREATE INDEX editions_language ON editions (language);
CREATE INDEX editions_year ON editions (year);
CREATE INDEX item_files_format ON item_files (format);

-- The condition copy field, which the library filters by.
ALTER TABLE items ADD COLUMN condition TEXT
    GENERATED ALWAYS AS (CAST(fields ->> '$.condition' AS TEXT)) VIRTUAL;

CREATE INDEX items_condition ON items (condition);

-- The rows that the last bulk change of works changed, each with its values before and after the
-- change, so that the change can be undone once, also after a restart. Each row names one work,
-- edition, or item; its values are those that a bulk change sets.
CREATE TABLE bulk_operations (
    position INTEGER PRIMARY KEY,
    work_id INTEGER REFERENCES works (id) ON DELETE CASCADE,
    edition_id INTEGER REFERENCES editions (id) ON DELETE CASCADE,
    item_id TEXT REFERENCES items (id) ON DELETE CASCADE,
    previous TEXT NOT NULL CHECK (json_valid(previous) AND json_type(previous) = 'object'),
    applied TEXT NOT NULL CHECK (json_valid(applied) AND json_type(applied) = 'object'),
    applied_at TEXT NOT NULL,
    CHECK ((work_id IS NOT NULL) + (edition_id IS NOT NULL) + (item_id IS NOT NULL) = 1)
) STRICT;
