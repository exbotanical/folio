CREATE TABLE agents (
    id INTEGER PRIMARY KEY,
    authorized_name TEXT NOT NULL,
    display_name TEXT NOT NULL,
    sort_name TEXT NOT NULL,
    lc_uri TEXT UNIQUE,
    wikidata_id TEXT UNIQUE,
    original_script_name TEXT,
    notes TEXT
) STRICT;

CREATE TABLE agent_aliases (
    id INTEGER PRIMARY KEY,
    agent_id INTEGER NOT NULL REFERENCES agents (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    UNIQUE (agent_id, name)
) STRICT;

-- Pseudonymous identities of one person; each pair is stored once, with the lower id first.
CREATE TABLE agent_links (
    agent_id INTEGER NOT NULL REFERENCES agents (id) ON DELETE CASCADE,
    linked_agent_id INTEGER NOT NULL REFERENCES agents (id) ON DELETE CASCADE,
    PRIMARY KEY (agent_id, linked_agent_id),
    CHECK (agent_id < linked_agent_id)
) STRICT;

CREATE INDEX agent_links_linked ON agent_links (linked_agent_id);

CREATE TABLE works (
    id INTEGER PRIMARY KEY,
    preferred_title TEXT NOT NULL,
    original_language TEXT,
    first_published TEXT,
    work_type TEXT NOT NULL
        CHECK (work_type IN ('monograph', 'serial', 'article', 'anthology', 'comic', 'audio')),
    form TEXT,
    form_source TEXT CHECK (form_source IN ('rule', 'manual')),
    notes TEXT,
    fields TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(fields) AND json_type(fields) = 'object'),
    CHECK ((form IS NULL) = (form_source IS NULL))
) STRICT;

CREATE TABLE work_titles (
    id INTEGER PRIMARY KEY,
    work_id INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    language TEXT
) STRICT;

CREATE INDEX work_titles_work ON work_titles (work_id);

CREATE TABLE work_contributions (
    work_id INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    agent_id INTEGER NOT NULL REFERENCES agents (id),
    role TEXT NOT NULL,
    PRIMARY KEY (work_id, position)
) STRICT;

CREATE INDEX work_contributions_agent ON work_contributions (agent_id);

CREATE TABLE work_relations (
    work_id INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    kind TEXT NOT NULL
        CHECK (kind IN ('translation_of', 'free_translation_of', 'adaptation_of', 'contains')),
    target_work_id INTEGER NOT NULL REFERENCES works (id),
    PRIMARY KEY (work_id, position),
    CHECK (work_id <> target_work_id)
) STRICT;

CREATE INDEX work_relations_target ON work_relations (target_work_id);

CREATE TABLE editions (
    id INTEGER PRIMARY KEY,
    work_id INTEGER NOT NULL REFERENCES works (id),
    title_proper TEXT NOT NULL,
    subtitle TEXT,
    non_filing INTEGER NOT NULL DEFAULT 0 CHECK (non_filing >= 0),
    language TEXT,
    translated_from TEXT,
    publisher TEXT,
    place TEXT,
    year INTEGER,
    edition_statement TEXT,
    series_title TEXT,
    series_number TEXT,
    notes TEXT,
    fields TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(fields) AND json_type(fields) = 'object')
) STRICT;

CREATE INDEX editions_work ON editions (work_id);

CREATE TABLE edition_identifiers (
    edition_id INTEGER NOT NULL REFERENCES editions (id) ON DELETE CASCADE,
    scheme TEXT NOT NULL
        CHECK (scheme IN ('isbn13', 'isbn10', 'lccn', 'oclc', 'olid', 'doi', 'issn')),
    value TEXT NOT NULL,
    PRIMARY KEY (edition_id, scheme, value)
) STRICT;

CREATE INDEX edition_identifiers_value ON edition_identifiers (scheme, value);

CREATE TABLE edition_contributions (
    edition_id INTEGER NOT NULL REFERENCES editions (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    agent_id INTEGER NOT NULL REFERENCES agents (id),
    role TEXT NOT NULL,
    PRIMARY KEY (edition_id, position)
) STRICT;

CREATE INDEX edition_contributions_agent ON edition_contributions (agent_id);

CREATE TABLE edition_parts (
    id INTEGER PRIMARY KEY,
    edition_id INTEGER NOT NULL REFERENCES editions (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    designation TEXT NOT NULL,
    title TEXT,
    UNIQUE (edition_id, position),
    UNIQUE (id, edition_id)
) STRICT;

CREATE TABLE edition_classifications (
    edition_id INTEGER NOT NULL REFERENCES editions (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    scheme TEXT NOT NULL CHECK (scheme IN ('lcc', 'lcsh', 'lcgft', 'ddc', 'wikidata_genre')),
    value TEXT NOT NULL,
    source TEXT,
    PRIMARY KEY (edition_id, position)
) STRICT;

CREATE TABLE items (
    id TEXT PRIMARY KEY,
    edition_id INTEGER NOT NULL REFERENCES editions (id),
    part_id INTEGER,
    kind TEXT NOT NULL CHECK (kind IN ('file', 'physical')),
    fields TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(fields) AND json_type(fields) = 'object'),
    notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    -- A part must belong to the item's edition.
    FOREIGN KEY (part_id, edition_id) REFERENCES edition_parts (id, edition_id)
) STRICT;

CREATE INDEX items_edition ON items (edition_id);

CREATE TABLE item_files (
    item_id TEXT PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
    path TEXT NOT NULL UNIQUE,
    format TEXT NOT NULL,
    byte_size INTEGER NOT NULL CHECK (byte_size >= 0),
    sha256 TEXT NOT NULL,
    partial_md5 TEXT NOT NULL
) STRICT;

CREATE INDEX item_files_partial_md5 ON item_files (partial_md5);

CREATE TABLE locations (
    id INTEGER PRIMARY KEY,
    parent_id INTEGER REFERENCES locations (id),
    name TEXT NOT NULL,
    UNIQUE (parent_id, name)
) STRICT;

CREATE TABLE item_location (
    item_id TEXT PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
    location_id INTEGER NOT NULL REFERENCES locations (id)
) STRICT;

CREATE INDEX item_location_location ON item_location (location_id);

CREATE TABLE loans (
    id INTEGER PRIMARY KEY,
    item_id TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    borrower TEXT NOT NULL,
    loaned_at TEXT NOT NULL,
    due_at TEXT,
    returned_at TEXT,
    CHECK (returned_at IS NULL OR returned_at >= loaned_at)
) STRICT;

CREATE INDEX loans_item ON loans (item_id);

-- An item is on at most one open loan.
CREATE UNIQUE INDEX loans_open ON loans (item_id) WHERE returned_at IS NULL;

CREATE TABLE subjects (
    key TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    parent_key TEXT REFERENCES subjects (key),
    position INTEGER NOT NULL
) STRICT;

CREATE TABLE work_subjects (
    work_id INTEGER NOT NULL REFERENCES works (id) ON DELETE CASCADE,
    subject_key TEXT NOT NULL REFERENCES subjects (key),
    source TEXT NOT NULL CHECK (source IN ('rule', 'manual')),
    PRIMARY KEY (work_id, subject_key)
) STRICT;

CREATE INDEX work_subjects_subject ON work_subjects (subject_key);

CREATE TABLE intake_entries (
    id INTEGER PRIMARY KEY,
    source TEXT NOT NULL CHECK (source IN ('inbox', 'capture')),
    path TEXT,
    payload TEXT CHECK (payload IS NULL OR json_valid(payload)),
    status TEXT NOT NULL
        CHECK (status IN ('pending', 'identified', 'review', 'applied', 'rejected')),
    proposal TEXT CHECK (proposal IS NULL OR json_valid(proposal)),
    error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK ((source = 'inbox') = (path IS NOT NULL)),
    CHECK ((source = 'capture') = (payload IS NOT NULL))
) STRICT;

CREATE INDEX intake_entries_status ON intake_entries (status);

CREATE TABLE capture_photos (
    id INTEGER PRIMARY KEY,
    entry_id INTEGER NOT NULL REFERENCES intake_entries (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    path TEXT NOT NULL,
    UNIQUE (entry_id, position)
) STRICT;

CREATE TABLE kosync_users (
    username TEXT PRIMARY KEY,
    -- The key as the kosync protocol sends it, which KOReader derives from the password.
    password_hash TEXT NOT NULL
) STRICT;

CREATE TABLE kosync_progress (
    username TEXT NOT NULL REFERENCES kosync_users (username) ON DELETE CASCADE,
    document TEXT NOT NULL,
    progress TEXT NOT NULL,
    percentage REAL NOT NULL,
    device TEXT NOT NULL,
    device_id TEXT NOT NULL,
    timestamp INTEGER NOT NULL,
    PRIMARY KEY (username, document)
) STRICT;

-- Full-text search: one document per work, whose rowid is the work's id. `titles` holds the
-- work's preferred and variant titles and its editions' titles and subtitles; `names` holds the
-- names and aliases of every agent who contributed to the work or to one of its editions.
CREATE VIRTUAL TABLE work_search USING fts5 (
    titles,
    names,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE VIEW work_agents (work_id, agent_id) AS
SELECT work_id, agent_id FROM work_contributions
UNION
SELECT editions.work_id, edition_contributions.agent_id
FROM edition_contributions
JOIN editions ON editions.id = edition_contributions.edition_id;

CREATE VIEW work_search_source (work_id, titles, names) AS
SELECT
    works.id,
    concat_ws(
        ' ',
        works.preferred_title,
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

-- Each trigger below rebuilds the documents of the works that its change affects.

CREATE TRIGGER works_search_insert AFTER INSERT ON works BEGIN
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source WHERE work_id = new.id;
END;

CREATE TRIGGER works_search_update AFTER UPDATE ON works BEGIN
    DELETE FROM work_search WHERE rowid IN (old.id, new.id);
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source WHERE work_id IN (old.id, new.id);
END;

CREATE TRIGGER works_search_delete AFTER DELETE ON works BEGIN
    DELETE FROM work_search WHERE rowid = old.id;
END;

CREATE TRIGGER work_titles_search_insert AFTER INSERT ON work_titles BEGIN
    DELETE FROM work_search WHERE rowid = new.work_id;
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source WHERE work_id = new.work_id;
END;

CREATE TRIGGER work_titles_search_update AFTER UPDATE ON work_titles BEGIN
    DELETE FROM work_search WHERE rowid IN (old.work_id, new.work_id);
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (old.work_id, new.work_id);
END;

CREATE TRIGGER work_titles_search_delete AFTER DELETE ON work_titles BEGIN
    DELETE FROM work_search WHERE rowid = old.work_id;
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source WHERE work_id = old.work_id;
END;

CREATE TRIGGER editions_search_insert AFTER INSERT ON editions BEGIN
    DELETE FROM work_search WHERE rowid = new.work_id;
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source WHERE work_id = new.work_id;
END;

CREATE TRIGGER editions_search_update AFTER UPDATE ON editions BEGIN
    DELETE FROM work_search WHERE rowid IN (old.work_id, new.work_id);
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (old.work_id, new.work_id);
END;

CREATE TRIGGER editions_search_delete AFTER DELETE ON editions BEGIN
    DELETE FROM work_search WHERE rowid = old.work_id;
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source WHERE work_id = old.work_id;
END;

CREATE TRIGGER work_contributions_search_insert AFTER INSERT ON work_contributions BEGIN
    DELETE FROM work_search WHERE rowid = new.work_id;
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source WHERE work_id = new.work_id;
END;

CREATE TRIGGER work_contributions_search_update AFTER UPDATE ON work_contributions BEGIN
    DELETE FROM work_search WHERE rowid IN (old.work_id, new.work_id);
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (old.work_id, new.work_id);
END;

CREATE TRIGGER work_contributions_search_delete AFTER DELETE ON work_contributions BEGIN
    DELETE FROM work_search WHERE rowid = old.work_id;
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source WHERE work_id = old.work_id;
END;

CREATE TRIGGER edition_contributions_search_insert AFTER INSERT ON edition_contributions BEGIN
    DELETE FROM work_search
    WHERE rowid IN (SELECT work_id FROM editions WHERE id = new.edition_id);
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (SELECT work_id FROM editions WHERE id = new.edition_id);
END;

CREATE TRIGGER edition_contributions_search_update AFTER UPDATE ON edition_contributions BEGIN
    DELETE FROM work_search
    WHERE rowid IN (SELECT work_id FROM editions WHERE id IN (old.edition_id, new.edition_id));
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (SELECT work_id FROM editions WHERE id IN (old.edition_id, new.edition_id));
END;

CREATE TRIGGER edition_contributions_search_delete AFTER DELETE ON edition_contributions BEGIN
    DELETE FROM work_search
    WHERE rowid IN (SELECT work_id FROM editions WHERE id = old.edition_id);
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (SELECT work_id FROM editions WHERE id = old.edition_id);
END;

CREATE TRIGGER agents_search_update AFTER UPDATE ON agents BEGIN
    DELETE FROM work_search
    WHERE rowid IN (SELECT work_id FROM work_agents WHERE agent_id IN (old.id, new.id));
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (SELECT work_id FROM work_agents WHERE agent_id IN (old.id, new.id));
END;

CREATE TRIGGER agent_aliases_search_insert AFTER INSERT ON agent_aliases BEGIN
    DELETE FROM work_search
    WHERE rowid IN (SELECT work_id FROM work_agents WHERE agent_id = new.agent_id);
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (SELECT work_id FROM work_agents WHERE agent_id = new.agent_id);
END;

CREATE TRIGGER agent_aliases_search_update AFTER UPDATE ON agent_aliases BEGIN
    DELETE FROM work_search
    WHERE rowid IN (
        SELECT work_id FROM work_agents WHERE agent_id IN (old.agent_id, new.agent_id)
    );
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (
        SELECT work_id FROM work_agents WHERE agent_id IN (old.agent_id, new.agent_id)
    );
END;

CREATE TRIGGER agent_aliases_search_delete AFTER DELETE ON agent_aliases BEGIN
    DELETE FROM work_search
    WHERE rowid IN (SELECT work_id FROM work_agents WHERE agent_id = old.agent_id);
    INSERT INTO work_search (rowid, titles, names)
    SELECT work_id, titles, names FROM work_search_source
    WHERE work_id IN (SELECT work_id FROM work_agents WHERE agent_id = old.agent_id);
END;
