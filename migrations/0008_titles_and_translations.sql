-- A work's title in its original language, beside its preferred title, which is the English title
-- where one is known.
ALTER TABLE works ADD COLUMN original_title TEXT;

-- Whether an edition is a translation, and whether the rules or a person decided it. The rules
-- mark an edition whose language differs from its work's original language, or that names a
-- translator.
ALTER TABLE editions ADD COLUMN is_translation INTEGER NOT NULL DEFAULT 0
    CHECK (is_translation IN (0, 1));
ALTER TABLE editions ADD COLUMN translation_source TEXT NOT NULL DEFAULT 'rule'
    CHECK (translation_source IN ('rule', 'manual'));

UPDATE editions
SET is_translation = 1
WHERE EXISTS (
    SELECT 1 FROM edition_contributions
    WHERE edition_id = editions.id AND role = 'trl'
)
OR EXISTS (
    SELECT 1 FROM works
    WHERE works.id = editions.work_id
    AND works.original_language IS NOT NULL
    AND editions.language IS NOT NULL
    AND works.original_language <> editions.language
);

-- The page count of an edition, which the form rules read.
ALTER TABLE editions ADD COLUMN pages INTEGER CHECK (pages > 0);

-- The classification that made the rules choose a work's form or assign it a subject, as JSON
-- with its scheme, value, and source. A rule form without one is the unverified fallback.
ALTER TABLE works ADD COLUMN form_evidence TEXT
    CHECK (form_evidence IS NULL OR (json_valid(form_evidence) AND form_source = 'rule'));
ALTER TABLE work_subjects ADD COLUMN evidence TEXT
    CHECK (evidence IS NULL OR (json_valid(evidence) AND source = 'rule'));

-- The labels of Wikidata main subjects (P921) join the classification schemes.
CREATE TABLE edition_classifications_new (
    edition_id INTEGER NOT NULL REFERENCES editions (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    scheme TEXT NOT NULL
        CHECK (scheme IN ('lcc', 'lcsh', 'lcgft', 'ddc', 'wikidata_genre', 'wikidata_subject')),
    value TEXT NOT NULL,
    source TEXT,
    PRIMARY KEY (edition_id, position)
) STRICT;

INSERT INTO edition_classifications_new (edition_id, position, scheme, value, source)
SELECT edition_id, position, scheme, value, source FROM edition_classifications;

DROP TABLE edition_classifications;
ALTER TABLE edition_classifications_new RENAME TO edition_classifications;

-- The search document's titles include the original title.
DROP VIEW work_search_source;

CREATE VIEW work_search_source (work_id, titles, names) AS
SELECT
    works.id,
    concat_ws(
        ' ',
        works.preferred_title,
        works.original_title,
        (SELECT group_concat(title, ' ') FROM work_titles WHERE work_id = works.id),
        (
            SELECT group_concat(concat_ws(' ', title_proper, subtitle), ' ')
            FROM editions
            WHERE work_id = works.id
        )
    ),
    (
        SELECT group_concat(
            concat_ws(
                ' ',
                agents.authorized_name,
                agents.display_name,
                agents.original_script_name,
                (SELECT group_concat(name, ' ') FROM agent_aliases WHERE agent_id = agents.id)
            ),
            ' '
        )
        FROM agents
        WHERE agents.id IN (SELECT agent_id FROM work_agents WHERE work_id = works.id)
    )
FROM works;

DELETE FROM work_search;
INSERT INTO work_search (rowid, titles, names)
SELECT work_id, titles, names FROM work_search_source;
