# folio

`folio` catalogues books, pamphlets, zines, articles, comics, and audiobooks in a SQLite
database. It records each work, its editions, and the files and physical copies that carry
them, names files by one standard, and sorts works into a configured subject tree and form
vocabulary from their Library of Congress classifications.

## Usage

```text
folio init            Writes the default configuration unless it exists, and creates the
                      archive root and the database
folio doctor          Checks the configuration, the archive root, the database, and that
                      the archive's files match their records
folio import PATH...  Records files as an inbox, identifies each new one, and prints its
                      proposal; --apply files each proposal that scores at or above
                      intake.apply_threshold
folio serve           Serves the manager app, the API, OPDS, and KOReader sync on
                      server.ui, and the phone capture app on server.capture
folio kosync add-user NAME
                      Adds a KOReader sync account; the password is read from the
                      terminal or from the first line of standard input
folio openapi         Prints the OpenAPI document of the API
folio fields          Prints the configured user fields
folio genres apply    Re-evaluates the genre rules for every work from its stored
                      classifications
```

Both listeners bind `127.0.0.1` unless the configuration names another address. Each accepts
only requests whose `Host` is a loopback name, its own address, or a name in `server.hosts`,
such as the address a TLS reverse proxy serves the capture app under.

Every command reads `folio/config.toml` in `$XDG_CONFIG_HOME` (default `~/.config`), or the
file that `--config PATH` names. Errors exit with status 1, and usage errors with status 2.

## Development

Prerequisites: Rust at the version in `rust-toolchain.toml`, Node.js at the version in
`web/.nvmrc`, and [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov).

```bash
scripts/check.bash
```

`check.bash` installs, type-checks, lints, format-checks, tests, and builds the web apps in
`web/`, failing below 90% line coverage. It then checks the lock file, formatting, and lints,
and runs the Rust tests, failing below 90% line coverage.
