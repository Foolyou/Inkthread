#!/usr/bin/env bash
set -euo pipefail
profile=${1:-dev}
dir=$profile
if [[ $dir = dev ]]; then dir=debug; fi
site=crates/ui/web
cargo build --locked -p inkthread-ui --target wasm32-unknown-unknown --profile "$profile"
wasm-bindgen "target/wasm32-unknown-unknown/$dir/inkthread_ui.wasm" --target web --out-dir "$site" --no-typescript
sed -i 's/from "nsh"/from ".\/clock.js"/' "$site/inkthread_ui.js"
