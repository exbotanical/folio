-- Every work has a reading status: not read, reading, read, or abandoned. A work without a status
-- and a work marked as wanted are not read. A date needs a status other than not read, and a
-- work is finished no earlier than it was started.
CREATE TEMPORARY TABLE reading_before AS
SELECT
    id,
    CASE WHEN reading_status IN ('reading', 'read', 'abandoned') THEN reading_status END AS status,
    reading_started AS started,
    reading_finished AS finished
FROM works;

DROP INDEX works_reading_status;
ALTER TABLE works DROP COLUMN reading_finished;
ALTER TABLE works DROP COLUMN reading_started;
ALTER TABLE works DROP COLUMN reading_status;

ALTER TABLE works ADD COLUMN reading_status TEXT NOT NULL DEFAULT 'not_read'
    CHECK (reading_status IN ('not_read', 'reading', 'read', 'abandoned'));
ALTER TABLE works ADD COLUMN reading_started TEXT
    CHECK (
        reading_started IS NULL
        OR (reading_status <> 'not_read' AND date(reading_started) IS reading_started)
    );
ALTER TABLE works ADD COLUMN reading_finished TEXT
    CHECK (
        reading_finished IS NULL
        OR (
            reading_status <> 'not_read'
            AND date(reading_finished) IS reading_finished
            AND (reading_started IS NULL OR reading_finished >= reading_started)
        )
    );

UPDATE works
SET
    reading_status = before.status,
    reading_started = before.started,
    reading_finished = before.finished
FROM reading_before AS before
WHERE before.id = works.id AND before.status IS NOT NULL;

DROP TABLE reading_before;

CREATE INDEX works_reading_status ON works (reading_status);
