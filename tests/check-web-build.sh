#!/usr/bin/env bash
# A host build with the web feature still compiles the native connection page.
# Compile for the browser too, applying the warning check to the app itself.
set -euo pipefail
cargo rustc --locked --package groundstation_frontend --bin groundstation_frontend \
    --target wasm32-unknown-unknown --no-default-features --features web -- -D warnings
