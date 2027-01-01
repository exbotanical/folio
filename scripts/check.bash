#!/usr/bin/env bash
#desc           :Runs every gate: the web apps' install, type check, lint, format, unit tests with
#                a line coverage floor, and build; then the lock check, format, lint, and the
#                tests with a line coverage floor.
#===============================================================================

set -euo pipefail

readonly COVERAGE_FLOOR=90

# The web unit tests' coverage floor is set in web/vite.config.ts.
check_web() {
    npm --prefix web ci --silent
    npm --prefix web run --silent typecheck
    npm --prefix web run --silent lint
    npm --prefix web run --silent format:check
    npm --prefix web test --silent
    npm --prefix web run --silent build > /dev/null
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
