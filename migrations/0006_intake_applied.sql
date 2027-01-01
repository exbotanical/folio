-- The work that applying an entry filed it under, and whether folio applied it without a person's
-- review because it reached the apply threshold.
ALTER TABLE intake_entries ADD COLUMN applied_work INTEGER REFERENCES works (id) ON DELETE SET NULL;
ALTER TABLE intake_entries ADD COLUMN applied_automatically INTEGER NOT NULL DEFAULT 0
    CHECK (applied_automatically IN (0, 1));
