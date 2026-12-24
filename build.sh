#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --locked --target-dir target
install -m755 target/release/nitroarch ./nitroarch
if strip --help 2>&1 | grep -q -- '--strip-section-headers'; then
    strip --strip-section-headers nitroarch
fi
