#!/bin/sh
# Reproduce the Definition of Done on a local machine. No network required.
set -eu
cd "$(dirname "$0")/.."

echo "== release build (zero warnings expected)"
cargo build --release

echo "== workspace tests (debug)"
cargo test --workspace

echo "== workspace tests (release)"
cargo test --workspace --release

if [ -d node_modules/playwright ]; then
  echo "== browser acceptance"
  cargo build --release
  node tests/studio.spec.mjs
else
  echo "== browser acceptance skipped: run 'npm install' first"
fi

echo "== quick fuzz smoke"
cargo run --release -p glyph-fuzz -- --mode fonts --iterations 250

echo "== benchmark smoke (not a statistical run)"
cargo run --release -p glyph-bench | tail -12

echo "VERIFY OK"
