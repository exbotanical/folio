# folio

`folio` catalogues books, pamphlets, zines, articles, comics, and audiobooks in a SQLite
database. It records each work, its editions, and the files and physical copies that carry
them, names files by one standard, and sorts works into a configured subject tree and form
vocabulary from their Library of Congress classifications. It identifies new files and
physical copies through Open Library, the Library of Congress, and Wikidata, files each
identification that matches with confidence, and keeps every filed value editable in a web app,
where a person reviews the rest. Books reach reading devices
through OPDS and KOReader sync, and a phone app records physical copies by barcode and photo.

## Install

Each release publishes a static x86_64 Linux binary as
`folio-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz` with a `.sha256` file beside it:

```bash
sha256sum --check folio-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz.sha256
tar -xzf folio-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz
install -m 755 folio-vX.Y.Z-x86_64-unknown-linux-musl/folio ~/.local/bin/
folio init
```

`folio init` writes the default configuration, with every default written out, and creates
the archive root and the database.

### Running as a systemd user service

`serve --port` sets the port of the manager app's listener and keeps the address of
`server.ui`. This unit, saved as `~/.config/systemd/user/folio.service`, runs folio on port
8350:

```ini
[Unit]
Description=folio

[Service]
Environment=PORT=8350
ExecStart=%h/.local/bin/folio serve --port ${PORT}
Restart=on-failure

[Install]
WantedBy=default.target
```

```bash
systemctl --user daemon-reload
systemctl --user enable --now folio.service
```

### Behind a path-prefix reverse proxy

folio serves the manager app, the API, OPDS, and KOReader sync below a path prefix when a
reverse proxy forwards each request under the prefix to folio's listener without the prefix,
and names the prefix in `X-Forwarded-Prefix`. For a proxy that serves folio at
`http://books.example/folio/` and forwards to `127.0.0.1:8350`:

1. The proxy sends `X-Forwarded-Prefix: /folio`. folio accepts a prefix of path segments of
   letters, digits, `-`, `.`, `_`, and `~`, without a trailing slash, and ignores any other
   value.
2. The proxy passes the browser's `Host` on, and `server.hosts` names it:

   ```toml
   [server]
   hosts = ["books.example"]
   ```

3. The proxy redirects `/folio` to `/folio/`, where the manager app opens. OPDS is at
   `http://books.example/folio/opds`, and KOReader's custom sync server setting takes
   `http://books.example/folio/kosync`.

Each page's base element names the prefix, and the apps request their files and the API
relative to it; the OPDS feeds' links are absolute paths under the prefix. The capture app
works at the root of its listener and below a prefix alike.

## Configuration

Every command reads `folio/config.toml` in `$XDG_CONFIG_HOME` (default `~/.config`), or the
file that `--config PATH` names. Each path is absolute or starts with `~/`.

| Section | Keys and defaults |
| --- | --- |
| `[archive]` | `root`, the flat folder of the archive's files (`$XDG_DATA_HOME/folio/books`); `database` (`<root>/catalog.db`); `covers`, the folder of the Open Library cover images that folio fetches once each (`$XDG_DATA_HOME/folio/covers`) |
| `[intake]` | `inbox`, the patterns of the folders and files that a scan reads (`["~/Downloads"]`; see [The inbox](#the-inbox)); `audiobooks`, the patterns of the folders that a scan records as audiobooks (none; see [Audiobooks](#audiobooks)); `ignore`, the patterns of the folders and files that a scan never reads (none); `settle_seconds`, how long a file's size and modification time stay unchanged before a scan records it (`30`); `captures`, the folder of capture photos (`$XDG_DATA_HOME/folio/captures`); `apply_threshold`, the score from 0 to 1 at which the top candidate of an inbox file is filed without review (`0.7`); `watch`, whether `folio serve` scans the inbox patterns every 60 seconds and identifies their new files, as a scan from the manager app then does too (`true`); `auto_apply`, whether an identification files an inbox file whose top candidate reaches `apply_threshold` and whose draft can be filed as it is (`true`) |
| `[server]` | `ui`, the listener of the manager app, the API, OPDS, and KOReader sync (`127.0.0.1:8350`); `capture`, the listener of the phone capture app (`127.0.0.1:8351`); `hosts`, the further names that a request's `Host` may carry, such as the name or address that a reverse proxy serves folio under and passes on as the `Host` (none) |
| `[checks.malware]` | `enabled`, whether every inbox file and capture photo is scanned with ClamAV before it is identified (`true`; see [Checks](#checks)); `signature_max_age_days`, the age of the signatures above which the check and `folio doctor` warn (`3`); `parallel_scans`, the clamdscan processes that scan at once, at most clamd's `MaxThreads` (`8`) |
| `[sources]` | `user_agent_contact`, the email address that Open Library and Wikidata ask automated clients for (none); `openlibrary.enabled`, `loc.enabled`, `locnames.enabled`, `wikidata.enabled` (`true`) |
| `[naming]` | `title_case`, Chicago title case for English titles in file names (`true`); `item_id`, the item ID at the end of each file name (`true`) |
| `[[fields]]` | User fields, each with `name`, `applies_to` (`work`, `edition`, `item`, or `physical`), `type` (`text`, `integer`, `decimal`, `money`, `boolean`, `date`, or `enum` with `values`), and optional `label` and `enabled`; the defaults are the copy fields of a physical book, such as condition, binding, and price |
| `[appearance]` | `theme`, the theme used while no selection names one (`default`); `themes_dir`, the folder of the custom themes (`$XDG_CONFIG_HOME/folio/themes`; see [Appearance and themes](#appearance-and-themes)) |
| `[genres]` | `subjects`, the subject tree: each node has a `key` path such as `philosophy/ethics`, a `label`, and the `lcsh` headings, `wikidata` main subjects, and `lcc` ranges that place a work under it |
| `[forms]` | `vocabulary`, the forms with the `lcgft` terms, `lcsh_subdivisions`, and `wikidata` genres that map to each, and for a Wikidata genre the checks `wikidata_lcc` (the LCC classes it is accepted in), `wikidata_max_pages`, and `wikidata_min_pages`; `monograph_fallback`, the form of a book that no classification supports, which is marked unverified (`nonfiction`) |

A `[[fields]]`, `[genres]`, or `[forms]` section in the file replaces the default list as a
whole. After a change to the subject tree or the forms, `folio genres apply` sorts the stored
works again without any lookup.

## Titles, forms, and subjects

A work's preferred title is the title that the catalogue displays, searches, serves over OPDS,
and names files by. It is the title proper of an English edition, else an English title that
the sources give (Open Library's translated titles, the Library of Congress's alternative and
translated titles), else the original title. The original title, such as the Library of
Congress uniform title `Untergang des Abendlandes`, is kept beside it and is searchable. An
edition is a translation when its language differs from the work's original language or it
names a translator; the review and the work page show the translators and let a person set the
translation status by hand.

Titles from the sources follow one standard: the Library of Congress's `--` becomes an em dash,
the ISBD punctuation that ends a transcribed title (` /`, ` :`, ` ;`, ` =`, ` ,`, a final
period) is removed, the part after ` : ` is the subtitle, and a title is never cut at a dash.
English titles and subtitles are stored in Chicago title case, and titles in other languages as
the source gives them: `Democracy--the god that failed :` is stored as `Democracy—The God That
Failed`.

A work's form comes from the first of these that gives one, and records the classification
that chose it:

1. An LCGFT term that the vocabulary maps, such as `Essays` or `Treatises`.
2. An LCSH form subdivision, such as `--Fiction` or `--Poetry`.
3. A Wikidata genre that the vocabulary maps, when the edition makes it plausible: by default a
   novel, short stories, poetry, or drama only for a work classed in LCC `P` or without an LCC
   number, an essay only for an edition of at most 150 pages, and a treatise only for one of at
   least 50 pages. Wikidata calls Marx's Capital and Spengler's The Decline of the West essays,
   which their page counts refuse.
4. For a book, `nonfiction`, marked "form unverified" on the entry and the work page; the
   library filters these works.

A work gets at most two rule subjects, the most specific first, each with the heading, main
subject, or class that chose it. The subjects that an LCSH heading places it under come first,
then those of a Wikidata main subject; an LCC range counts only when neither places it under any
subject, and a subject whose child subject also matches is left out. Subjects and forms set by
hand never change by rule.

`folio retitle` applies the title, translation, form, and subject rules to every archived work
from its stored values and classifications, and prints each change; `--apply` makes them and
renames each changed work's files to their standard names, one work at a time in one
transaction with its renames, so that a failure leaves that work's rows and files as they
were.

## Usage

```text
folio init            Writes the default configuration unless it exists, and creates the
                      archive root and the database
folio doctor          Checks the configuration, the archive root, the database, that the
                      archive's files and audiobook folders match their records, and,
                      with the malware check enabled, ClamAV's version, whether clamd
                      answers, and the age of the signatures
folio import PATH...  Records files, and folders that intake.audiobooks names, as an
                      inbox, identifies each new one, and prints its proposal; --apply
                      files each proposal that scores at or above
                      intake.apply_threshold
folio serve [--port PORT]
                      Serves the manager app, the API, OPDS, and KOReader sync on
                      server.ui, or on its address with port PORT, and the phone
                      capture app on server.capture, and with intake.watch
                      identifies the new files that the inbox patterns name
folio kosync add-user NAME
                      Adds a KOReader sync account; the password is read from the
                      terminal or from the first line of standard input
folio openapi         Prints the OpenAPI document of the API
folio fields          Prints the configured user fields
folio genres apply    Re-evaluates the genre rules for every work from its stored
                      classifications
folio retitle [--apply]
                      Prints the changes that the title, translation, form, and
                      subject rules make to every archived work; --apply makes them
                      and renames the changed works' files
```

Errors exit with status 1, and usage errors with status 2.

With the default listeners, `folio serve` serves these URLs:

| URL | Contents |
| --- | --- |
| `http://127.0.0.1:8350/` | The manager app: the library, the intake queue with the scan of the inbox, the review of each entry's candidates and draft, the entry of a physical copy by typed or scanned ISBN, the appearance, and the configured fields, subjects, and forms |
| `http://127.0.0.1:8350/api/openapi.json` | The OpenAPI document of the API under `/api` |
| `http://127.0.0.1:8350/opds` | The OPDS 2.0 catalogue, with recent additions, subjects, authors, forms, and search |
| `http://127.0.0.1:8350/kosync` | The KOReader sync server; KOReader's custom sync server setting takes this URL, with an account that `folio kosync add-user` created |
| `http://127.0.0.1:8351/` | The phone capture app, for a TLS reverse proxy to forward to |

Both listeners bind `127.0.0.1` unless the configuration names another address. Each accepts
only requests whose `Host` is a loopback name, its own address, or a name in `server.hosts`.

## The library

The manager app opens on the library. Its tree browses the works by subject, with an Unsorted
node for the works without one, by author, by form, or by shelf location, and counts the works
under each node that the filters select. The filters narrow the works by subject, form,
contributor in any role, edition language, publication year, format and copy, shelf location,
condition, loan, and reading status, and the search box matches titles and names within them.
The tree lists only the nodes with works under the current filters, and their parents; the
subject picker of the editors offers the whole subject tree. The page's URL carries the node,
the filters, the search, the sort, and the page, so that a view can be bookmarked. The tree
takes the arrow keys, Home, End, Enter to select a node, and Space to expand or collapse it;
the rows take Shift with a click, Space, or an arrow key to select a range.

A work's page shows the work, each edition, and each item. Open starts the default desktop
reader on a file through `xdg-open`, on the machine that folio runs on, so it serves a browser
on that machine only; Download saves the file; Copy path copies the file's absolute path. A physical copy is lent and returned from its
item, and the reading status (not read, reading, read, or abandoned; not read until set) and its
dates are set per work. KOReader's latest position shows
beside a file that a sync account has read. Edit turns the page into the review screen's
editor, and Save files the changes through the same checks as an apply.

Delete work removes the work from the catalogue with its editions, items, loans, subjects, and
reading status, and Delete on an item removes that one file or physical copy, such as the EPUB
of an edition whose PDF stays; the contributors stay in either case. A confirmation first lists
the files that the delete moves to the desktop Trash, where they can be restored; the
catalogue changes in one transaction, and the files move only after it commits.

Selecting rows opens the bulk edit panel, which sets or clears the form, the shelf location of
the physical copies, and user fields, and adds or removes subjects. Preview lists each value
that the change sets, with its value before, and Apply sets them. Undo restores the values that
the last applied change replaced, also after a restart, unless one of them has changed since.

Covers come from Open Library once per edition, under its limit of 100 cover requests per 5
minutes, and the browser loads them from folio only.

## The inbox

`intake.inbox` is a list of glob patterns over absolute paths, each absolute or starting with
`~/`. `*`, `?`, `[...]`, and `{a,b}` match within one path segment, and a `**` segment matches
any number of segments:

- A pattern that matches a folder reads the files directly in that folder, and none of its
  subfolders: `~/Downloads`.
- A pattern that matches a file reads that file: `~/Downloads/*.epub`.
- A `**` segment reads the folders and files at every depth below it:
  `~/Downloads/soulseek/**`.

`intake.ignore` is a list of patterns of the same form. A scan never reads a folder or file that
an ignore pattern matches, nor anything below such a folder, even when an inbox pattern with
`**` covers it. This configuration reads the files of `~/Downloads` and every folder below
`~/Downloads/soulseek`, except a download client's folders of partial and received files:

```toml
[intake]
inbox = ["~/Downloads", "~/Downloads/soulseek/**"]
ignore = ["~/Downloads/soulseek/incomplete", "~/Downloads/soulseek/received"]
```

A scan records only the files of a format that folio reads, EPUB, PDF, and `.m4b` audiobooks,
and passes over every other file without a message. It passes over hidden names, which start with `.`, and the names
that browsers and download clients give files they are still writing, which end in `.part`,
`.crdownload`, `.download`, or `.tmp`. It records a file only once its size and modification
time have stayed unchanged for `intake.settle_seconds`, so that a file that a download is still
writing is recorded at a later scan. `folio import` reads the paths that it is given, and every
folder below them, without these patterns and without the wait; a folder among them is an
audiobook only when an `intake.audiobooks` pattern matches it.

## Audiobooks

An audiobook is a folder of audio files, MP3, M4B, M4A, AAC, FLAC, Ogg Vorbis, Opus, or WAV,
directly in the folder or in its subfolders one level down, such as `CD1` and `Disc 2`; a
single `.m4b` file is an audiobook too. folio records the whole folder as one item, of the
format `audiobook`, whose work is an audio work, and names its narrators with the MARC role
`nrt` on the edition.

**A folder is an audiobook only when a pattern in `intake.audiobooks` matches it.** A folder of
audio files that only `intake.inbox` reaches, such as a music album in a download folder that
another program also reads, is never recorded, as no other file of an unknown format is. A
`.m4b` file is recorded wherever an inbox pattern reaches it. This configuration records each
folder in `~/Downloads/audiobooks` as one audiobook, and no folder of `~/Downloads/soulseek`:

```toml
[intake]
inbox = ["~/Downloads", "~/Downloads/soulseek/**"]
audiobooks = ["~/Downloads/audiobooks/*"]
ignore = ["~/Downloads/audiobooks/incomplete"]
```

An `intake.audiobooks` pattern has the form of an inbox pattern, with a leading `~/` expanded,
and names folders; a file that it matches is not read, and `intake.ignore` applies to it. Of the
folders that the patterns match, a folder inside another matched folder, such as a disc
subfolder that a `**` pattern also matches, is not an audiobook of its own. A pattern that ends
in a `*` segment, such as `~/Downloads/audiobooks/*`, names each audiobook folder once. The files
of a recorded folder are never recorded on their own.

A scan records a folder once the size and the modification time of every file and folder in it
have stayed unchanged for `intake.settle_seconds`, and never while a file in it has the name of
a partial download. Its recorded size is the total size of its files, and its SHA-256 is the
digest of each file's path below the folder and SHA-256, in path order; an audiobook has no
KOReader partial MD5. The malware check scans every file of the folder, and a finding in any
file blocks the entry.

Identification reads the tags of every audio file: the title from the album, else from the
first file's title; the authors from the album artist, else from the artist; the narrators from
the format's narrator field (MP4 `©nrt`, ID3 `TXXX:NARRATOR`, the Vorbis comment `NARRATOR`),
else from the composer; and the year, the publisher, the genre, the ISBN and the ASIN
(`TXXX:ISBN` and `TXXX:ASIN`, the iTunes atoms `ISBN` and `ASIN`, the Vorbis comments `ISBN` and
`ASIN`), the embedded cover, the count of the files, and their total duration. Several names in
one tag are separated by `;`. The sources are searched by the title and the author, or by the
tagged ISBN; the draft keeps the work and the titles of the top candidate, and the edition gets
the tagged identifiers, publisher, and year in place of a printed edition's.

Apply copies the folder, or a single `.m4b` into a new folder, to a staging folder in the
archive root, writes the catalogue's values into the tags of every audio file (the title as the
album, the authors as the album artist and the artist, the narrators, the year, and the work's
form as the genre, or `Audiobook` without one), keeping each file's track title and number, and
reads every file back. The folder then takes the standard name without an extension, its files
keeping their names, and the source folder is removed after the catalogue records it. A
failure leaves the source folder and the catalogue unchanged.

On the work page, an audiobook shows its count of audio files and their total duration, and its
cover is the picture that its files embed. Open starts the desktop's opener on the folder, Copy
path copies the folder's absolute path, and Download saves a ZIP archive of the folder, which
folio writes as it sends it. Delete moves the folder to the Trash; a duplicate's Replace moves the
replaced folder there. `folio doctor` checks each recorded folder's size and SHA-256 and reports
a folder in the archive root without a record, and `folio retitle` renames audiobook folders.
OPDS leaves audiobooks out, and the manager app does not play them.

## Intake

An entry's draft starts from its top candidate. A file with no ISBN and no embedded title is
searched for by the title, and the author of an `<author> - <title>` name, that its file name
gives. An inbox file whose checks pass, that duplicates no archived file, whose top candidate
reaches `intake.apply_threshold`, and whose draft has a title, a creator (an author or a
compiler, or an editor of an anthology or a serial), a year, and a subject is filed without
review while `intake.auto_apply` is on, and the
intake queue lists it as applied automatically, with a link to its work's editor. Another
entry waits in the queue for review, with the values it lacks listed on it, where Use candidate puts a candidate's values in the
draft, marks that candidate, and marks each value it changed until that value is edited. An
entry without a proposal, such as one whose lookups failed, is entered by hand from its
review page.

### Duplicates

An inbox file identical to an archived file, by the SHA-256 of the archived file or of the
inbox file it was filed from, is marked a duplicate of that item and rejected; folio never files
it, and the inbox file stays where it is. An inbox file of the same edition, volume, and format
as an archived file waits in review, which shows the archived item's name, format, and size
and applies it by one of three choices:

- Skip, the default, closes the entry as a duplicate and leaves the inbox file where it is.
- Replace files the new file as the archived item's file, with the item's record, shelf, and
  loans, and moves the old file to the Trash once the new one is filed.
- Keep both files the new file as another item of the edition.

Automatic intake never applies a duplicate. A further physical copy of an edition is never a
duplicate; the review counts the copies that the catalogue holds.

## Checks

Before folio identifies an inbox file or a capture, it scans the file and each photo for malware
with ClamAV, through clamd with `clamdscan --fdpass` when clamd answers and with `clamscan`
otherwise. folio keeps each result under the SHA-256 of the scanned content and never scans that
content again. A file in which ClamAV finds a signature is blocked: its entry shows the
signature, it is never applied, by hand or automatically, and it stays where it is until Move
to Trash moves it, or the capture's photos, to the Trash. A scan that fails, such as one without
`clamscan` installed, also blocks applying, and the entry shows the error until a later scan
succeeds; each identification and apply scans again. Signatures older than
`checks.malware.signature_max_age_days` produce a warning on the entry and in `folio doctor`,
and block nothing. With `checks.malware.enabled` off, nothing is scanned and the queue marks the
check skipped.

With the check enabled, ClamAV is a runtime requirement: the `clamav` package provides
`clamscan` and `freshclam`, which downloads the signatures (`sudo freshclam`, or its service),
and clamd, ClamAV's optional daemon, keeps the signatures loaded between scans.

## Appearance and themes

The manager app follows the system's light or dark appearance, or the one that Settings →
Appearance chooses, in one theme: the built-in `default` theme or a custom one. The capture app
uses the `default` theme.

### Theme files

A custom theme is a TOML file `<id>.toml` in the themes folder, whose id is the file name
without `.toml`: a lowercase letter or digit, then lowercase letters, digits, `-`, and `_`. The
file has a `name`, at least one of the tables `[light]` and `[dark]`, and an optional `[style]`
table:

- `name`: the name that Settings shows.
- `[light]` and `[dark]`: the colour tokens of that appearance. A theme with one of the tables
  uses it in both appearances; a theme with both follows the appearance.
- `[style]`: the fonts, radii, and label shape; each key that the table leaves out keeps the
  `default` theme's value.

Each token is a CSS custom property, `--` and the key with `_` as `-`, and each value a CSS
colour: a hex colour (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`) or an `rgb()`, `rgba()`, `hsl()`,
`hsla()`, or `oklch()` function. Each appearance table sets every required token:

| Token | Colours |
| --- | --- |
| `bg` | the page background |
| `surface`, `surface_2`, `surface_3` | panels, rows, and controls, from the lowest to the most raised |
| `line`, `line_strong` | hairlines and dividers, and the borders that stand out |
| `text`, `text_2`, `text_3` | body text, secondary text, and hints and labels |
| `accent` | primary buttons and the selected tab |
| `accent_text` | text on `accent` |
| `accent_ink` | links and accented text on surfaces |
| `accent_weak` | the background of a selected row or node |
| `ok`, `ok_weak` | success text and its background |
| `warn`, `warn_weak` | warning text and its background |
| `danger`, `danger_weak` | errors and destructive actions, and their background |
| `focus` | the keyboard focus ring |
| `shadow` | the shadow of menus, dialogs, and toasts |
| `control_line` | the borders of inputs and buttons |

The optional tokens take the value of the token in parentheses when a table leaves them out:
`add_bg` (`ok_weak`), `add_ink` (`ok`), `del_bg` (`danger_weak`), `del_ink` (`danger`), `chg_bg`
(`warn_weak`), and `chg_ink` (`warn`), which colour the values that a change adds, removes, and
alters in a preview or a candidate; and `tone_pending` (`text_3`), `tone_identified` (`ok`),
`tone_review` (`warn`), `tone_applied` (`accent`), and `tone_rejected` (`danger`), the marks of
the intake statuses.

The `[style]` keys are `font_sans` (body text), `font_mono` (identifiers and paths),
`font_display` (headings), `font_readout` (counts and scores), each a CSS `font-family` list;
`radius_1` and `radius_2`, the corner radii of controls and of panels, each a CSS length;
`label_case`, a CSS `text-transform` value for labels; and `label_tracking`, a CSS
`letter-spacing` value for labels.

A key of `[light]` or `[dark]` that is not a token of this list is ignored, and Settings lists
it as a warning on the theme, so a theme that sets another program's tokens also works here. A
theme is invalid when its file is not TOML, has a key or table other than `name`, `[light]`,
`[dark]`, and `[style]`, has an unknown `[style]` key, lacks a required token, or has a value
that is not a CSS colour or a style value with `;`, `{`, `}`, `<`, `>`, or `\`. Settings lists
an invalid theme with the reason and never applies it.

This theme recreates a dark, high-contrast instrument look in one appearance:

```toml
name = "Instrument"

[dark]
bg = "oklch(0.12 0.004 250)"
surface = "oklch(0.165 0.005 250)"
surface_2 = "oklch(0.2 0.005 250)"
surface_3 = "oklch(0.24 0.006 250)"
line = "oklch(0.34 0.006 250)"
line_strong = "oklch(0.52 0.006 250)"
text = "oklch(0.97 0.003 250)"
text_2 = "oklch(0.81 0.005 250)"
text_3 = "oklch(0.7 0.005 250)"
accent = "oklch(0.74 0.17 55)"
accent_text = "oklch(0.15 0.02 55)"
accent_ink = "oklch(0.78 0.16 58)"
accent_weak = "oklch(0.27 0.06 55)"
ok = "oklch(0.9 0.004 250)"
ok_weak = "oklch(0.24 0.006 250)"
warn = "oklch(0.78 0.16 58)"
warn_weak = "oklch(0.27 0.06 55)"
danger = "oklch(0.78 0.16 58)"
danger_weak = "oklch(0.27 0.06 55)"
focus = "oklch(0.78 0.16 58)"
shadow = "oklch(0 0 0 / 0.6)"
control_line = "oklch(0.58 0.006 250)"

[style]
font_display = "'Geist Mono', ui-monospace, monospace"
radius_1 = "3px"
radius_2 = "4px"
label_case = "uppercase"
label_tracking = "0.12em"
```

### Configuration and selection

`[appearance] themes_dir` names the themes folder (`$XDG_CONFIG_HOME/folio/themes`, with a
leading `~/` expanded); a missing folder offers no custom themes. `[appearance] theme` names the
theme used while no selection names one (`default`).

The selection is `$XDG_STATE_HOME/folio/appearance.toml` (`~/.local/state/folio/appearance.toml`),
with `theme = "<id>"` and `mode = "system"`, `"light"`, or `"dark"`. Its theme wins over
`[appearance] theme`, and a selected theme that is missing or invalid falls back to `default`;
without a mode the apps follow the system. Settings writes the file, and so may any other
program, such as a system theme switch; each write replaces the file through a temporary file
and keeps the keys it does not set.

### API

| Route | Response |
| --- | --- |
| `GET /api/appearance` | `{"theme", "mode", "themes": [{"id", "name", "appearances", "valid", "error", "warnings"}]}`: the theme and mode in effect, and every theme, `default` first |
| `PUT /api/appearance` | stores `{"theme"?, "mode"?}` in the selection and returns the body of `GET`; an unknown or invalid theme is refused with 422 |
| `GET /api/appearance/theme.css` | the theme in effect as CSS: the `[style]` properties on `:root`, and the tokens in `:root[data-appearance='light']` and `:root[data-appearance='dark']`, with `Cache-Control: no-cache` and an `ETag` |

The manager app links `theme.css`, sets `data-appearance` on the root element from the mode and
the system preference, and reads `GET /api/appearance` again when its window gains focus and
every 30 seconds, so that a change of the selection file reaches an open page. These routes are
on the manager app's listener only.

## The capture app on a phone

The capture app runs in the phone's browser as an installed web app. It scans ISBN barcodes
with the camera where the browser has `BarcodeDetector`, and accepts a typed ISBN in every
browser. A valid ISBN fills the title, subtitle, authors, publisher, and year, and the cover
photo, from the sources through folio; each value stays editable, and the person types them
when the lookup finds no record or folio is out of reach. The values the person keeps or types
replace the top candidate's in the capture's draft. It stores each capture, with its cover and title page photos and copy fields, in the
browser under its own UUID, and uploads the stored captures while it is open: at launch, when
the phone comes online, and every 60 seconds while any wait. A capture leaves the phone only
when folio acknowledges it, and folio records a resent capture once. The app also stores the
list of owned ISBNs, so that it reports a book that is already owned while offline.

Browsers give camera access and service workers only to pages served over HTTPS, so a TLS
reverse proxy on the LAN serves the capture listener. The proxy requires a client
certificate, so only a phone with a certificate from the phones' own authority reaches the
capture endpoints. The capture listener serves the app's files, `POST /api/captures`,
`GET /api/owned`, `GET /api/copy-fields`, `GET /api/isbn/{isbn}`, `GET /api/covers/{key}`,
and `/health`, and no route that changes the archive. The ISBN lookup reads the sources and
keeps the record's cover in `archive.covers`, which `GET /api/covers/{key}` then serves; neither
writes to the catalogue.

The example below uses Caddy on a machine with the LAN address `192.0.2.10`.

1. Create a certificate authority for the phones, and a certificate for each phone. Android
   reports a wrong password for a PKCS#12 file in OpenSSL 3's default encryption, so the export
   uses `-legacy`:

   ```bash
   openssl req -x509 -new -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 3650 \
     -subj '/CN=folio capture clients' -keyout clients-ca.key -out clients-ca.pem
   openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -subj '/CN=phone' \
     -keyout phone.key -out phone.csr
   openssl x509 -req -in phone.csr -CA clients-ca.pem -CAkey clients-ca.key -days 825 \
     -out phone.crt
   openssl pkcs12 -export -legacy -in phone.crt -inkey phone.key -out phone.p12
   ```

2. Configure Caddy in its JSON form. A TLS client sends no server name for an IP address, so
   the connection policy has no SNI matcher, `default_sni` names the address, and
   `strict_sni_host` is `false`: with client authentication, Caddy otherwise compares the
   missing server name with the `Host` and answers 421. The server has one site and requires
   a certificate on every connection, so turning the strict check off removes no protection.
   The internal issuer signs the address's certificate.

   ```json
   {
     "apps": {
       "http": {
         "servers": {
           "folio-capture": {
             "listen": ["192.0.2.10:443"],
             "automatic_https": { "disable_redirects": true },
             "strict_sni_host": false,
             "tls_connection_policies": [
               {
                 "default_sni": "192.0.2.10",
                 "client_authentication": {
                   "mode": "require_and_verify",
                   "ca": { "provider": "file", "pem_files": ["/etc/caddy/clients-ca.pem"] }
                 }
               }
             ],
             "routes": [
               {
                 "handle": [
                   { "handler": "reverse_proxy", "upstreams": [{ "dial": "127.0.0.1:8351" }] }
                 ]
               }
             ]
           }
         }
       },
       "tls": {
         "certificates": { "automate": ["192.0.2.10"] },
         "automation": {
           "policies": [{ "subjects": ["192.0.2.10"], "issuers": [{ "module": "internal" }] }]
         }
       }
     }
   }
   ```

3. Add the address to folio's configuration, so that the capture listener accepts the `Host`
   that the proxy passes on:

   ```toml
   [server]
   hosts = ["192.0.2.10"]
   ```

4. On the phone, install the root certificate of Caddy's internal issuer
   (`pki/authorities/local/root.crt` in Caddy's data directory) as a CA certificate, and
   `phone.p12` as a user certificate. Open `https://192.0.2.10`, choose the certificate when
   the browser asks for it, and install the app.

The app asks the browser to keep its storage and shows a warning while the browser does not,
because the browser may otherwise delete waiting captures when the phone runs short of space.
Installing the app is one of the signals on which Chrome grants the request.

## Development

Prerequisites: Rust at the version in `rust-toolchain.toml`, Node.js at the version in
`web/.nvmrc`, and [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov).

```bash
scripts/check.bash
```

`check.bash` installs the web apps' packages, checks that the generated API client matches
`web/openapi.json`, and type-checks, lints, format-checks, tests, and builds the web apps in
`web/`, failing below 90% line coverage. It then checks the lock file, formatting, and lints,
and runs the Rust tests, failing below 90% line coverage. One of the Rust tests fails when
`web/openapi.json` differs from the server's document.

After a change to the API, regenerate the document and the client:

```bash
cargo run -- openapi > web/openapi.json
npm --prefix web run generate
```

The browser tests run against builds of both apps and answer the API inside the browser:

```bash
npx --prefix web playwright install chromium
npm --prefix web run test:e2e -- --workers=4
```
