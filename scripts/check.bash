#!/usr/bin/env bash
#desc           :Runs every gate: the web apps' install, generated-client freshness, type check,
#                lint, format, unit tests with a line coverage floor, and build; then the lock
#                check, format, lint, and the tests with a line coverage floor.
#===============================================================================

set -euo pipefail

readonly COVERAGE_FLOOR=90
readonly GENERATED=web/src/api/generated

die() {
    printf '%s\n' "$@" >&2
    exit 1
}

# The web unit tests' coverage floor is set in web/vite.config.ts.
check_web() {
    npm --prefix web ci --silent
    check_generated_client
    npm --prefix web run --silent typecheck
    npm --prefix web run --silent lint
    npm --prefix web run --silent format:check
    npm --prefix web test --silent
    npm --prefix web run --silent build > /dev/null
}

# The client is generated from the committed web/openapi.json, and a Rust test fails when that
# file differs from the server's document, so neither check needs the binary.
check_generated_client() {
    npm --prefix web run --silent generate > /dev/null
    if [[ -n "$(git status --porcelain -- "$GENERATED")" ]]; then
        git -P status --short -- "$GENERATED" >&2
        die "$GENERATED differs from the client that web/openapi.json generates;" \
            'run npm --prefix web run generate and commit the result'
    fi
}

main() {
    local root
    root=$(CDPATH="" cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
    cd -- "$root"
    check_web
    cargo metadata --locked --format-version 1 > /dev/null
    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo llvm-cov --locked --fail-under-lines "$COVERAGE_FLOOR"
}

main "$@"
