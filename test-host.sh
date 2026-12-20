#!/usr/bin/env bash
# Runs the host unit tests of the layout crate. Must run outside the firmware directory,
# otherwise .cargo/config.toml (xtensa target, build-std) and the esp toolchain apply.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cd "${TMPDIR:-/tmp}"
exec cargo +stable test --manifest-path "$here/layout/Cargo.toml" "$@"
