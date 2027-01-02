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
| `[intake]` | `inbox`, the patterns of the folders and files that a scan reads (`["~/Downloads"]`; see [The inbox](#the-inbox)); `ignore`, the patterns of the folders and files that a scan never reads (none); `settle_seconds`, how long a file's size and modification time stay unchanged before a scan records it (`30`); `captures`, the folder of capture photos (`$XDG_DATA_HOME/folio/captures`); `apply_threshold`, the score from 0 to 1 at which the top candidate of an inbox file is filed without review (`0.7`); `watch`, whether `folio serve` scans the inbox patterns every 60 seconds and identifies their new files, as a scan from the manager app then does too (`true`); `auto_apply`, whether an identification files an inbox file whose top candidate reaches `apply_threshold` and whose draft can be filed as it is (`true`) |
| `[server]` | `ui`, the listener of the manager app, the API, OPDS, and KOReader sync (`127.0.0.1:8350`); `capture`, the listener of the phone capture app (`127.0.0.1:8351`); `hosts`, the further names that a request's `Host` may carry, such as the name or address that a reverse proxy serves folio under and passes on as the `Host` (none) |
| `[checks.malware]` | `enabled`, whether every inbox file and capture photo is scanned with ClamAV before it is identified (`true`; see [Checks](#checks)); `signature_max_age_days`, the age of the signatures above which the check and `folio doctor` warn (`3`); `parallel_scans`, the clamdscan processes that scan at once, at most clamd's `MaxThreads` (`8`) |
| `[sources]` | `user_agent_contact`, the email address that Open Library and Wikidata ask automated clients for (none); `openlibrary.enabled`, `loc.enabled`, `locnames.enabled`, `wikidata.enabled` (`true`) |
| `[naming]` | `title_case`, Chicago title case for English titles in file names (`true`); `item_id`, the item ID at the end of each file name (`true`) |
| `[[fields]]` | User fields, each with `name`, `applies_to` (`work`, `edition`, `item`, or `physical`), `type` (`text`, `integer`, `decimal`, `money`, `boolean`, `date`, or `enum` with `values`), and optional `label` and `enabled`; the defaults are the copy fields of a physical book, such as condition, binding, and price |
| `[genres]` | `subjects`, the subject tree: each node has a `key` path such as `philosophy/ethics`, a `label`, and the `lcc` ranges and `lcsh` headings that place a work under it |
| `[forms]` | `vocabulary`, the forms with the `lcgft` terms, `lcsh_subdivisions`, and `wikidata` genres that map to each; `monograph_fallback`, the form of a monograph that no mapping matches (`treatise`) |

A `[[fields]]`, `[genres]`, or `[forms]` section in the file replaces the default list as a
whole. After a change to the subject tree or the forms, `folio genres apply` sorts the stored
works again without any lookup.

## Usage

```text
folio init            Writes the default configuration unless it exists, and creates the
                      archive root and the database
folio doctor          Checks the configuration, the archive root, the database, that the
                      archive's files match their records, and, with the malware check
                      enabled, ClamAV's version, whether clamd answers, and the age of
                      the signatures
folio import PATH...  Records files as an inbox, identifies each new one, and prints its
                      proposal; --apply files each proposal that scores at or above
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
The page's URL carries the node, the filters, the search, the sort, and the page, so that a
view can be bookmarked. The tree takes the arrow keys, Home, End, and Enter; the rows take
Shift with a click, Space, or an arrow key to select a range.

A work's page shows the work, each edition, and each item. Open starts the default desktop
reader on a file through `xdg-open`, on the machine that folio runs on, so it serves a browser
on that machine only; Download saves the file. A physical copy is lent and returned from its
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

A scan records only the files of a format that folio reads, EPUB and PDF, and passes over every
other file without a message. It passes over hidden names, which start with `.`, and the names
that browsers and download clients give files they are still writing, which end in `.part`,
`.crdownload`, `.download`, or `.tmp`. It records a file only once its size and modification
time have stayed unchanged for `intake.settle_seconds`, so that a file that a download is still
writing is recorded at a later scan. `folio import` reads the paths that it is given, and every
folder below them, without these patterns and without the wait.

## Intake

An entry's draft starts from its top candidate. An inbox file whose checks pass, that
duplicates no archived file, and whose top candidate reaches `intake.apply_threshold` is filed
without review while `intake.auto_apply` is on, and the
intake queue lists it as applied automatically, with a link to its work's editor. Another
entry waits in the queue for review, where Use candidate puts a candidate's values in the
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

## Appearance

The apps follow the system's light or dark appearance. Settings in the manager app chooses
light, dark, or the system's, and one of three themes: Studio, Liner notes, and Instrument
panel. The browser keeps the choice.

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
