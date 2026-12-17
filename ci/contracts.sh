set -euo pipefail
packages=(-p inkthread-core -p inkthread-protocol -p inkthread-client)
cargo clippy --locked "${packages[@]}" --all-targets -- -D warnings
cargo test --locked "${packages[@]}" --tests --quiet
