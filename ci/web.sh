set -euo pipefail
target=wasm32-unknown-unknown
if [[ ${GITHUB_ACTIONS:-} == true ]]; then
    rustup target add "$target"
fi
for file in browser transport clock; do
    node --input-type=module --check < "crates/ui/web/$file.js"
done
cargo check --locked -p inkthread-ui --target "$target"
