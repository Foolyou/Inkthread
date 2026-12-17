set -euo pipefail
target=wasm32-unknown-unknown
if [[ ${GITHUB_ACTIONS:-} == true ]]; then
    rustup target add "$target"
fi
cargo check --locked -p inkthread-core --target "$target"
