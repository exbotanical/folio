# folio

`folio` catalogues books, pamphlets, zines, articles, comics, and audiobooks in a SQLite
database. It records each work, its editions, and the files and physical copies that carry
them, names files by one standard, and sorts works into a configured subject tree and form
vocabulary from their Library of Congress classifications.

## Usage

```text
folio init            Writes the default configuration unless it exists, and creates the
                      archive root and the database
folio doctor          Checks the configuration, the archive root, and the database
folio fields          Prints the configured user fields
folio genres apply    Re-evaluates the genre rules for every work from its stored
                      classifications
```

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
