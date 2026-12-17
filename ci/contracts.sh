set -euo pipefail
cargo fmt --all -- --check
cargo clippy --locked -p inkthread-core --all-targets -- -D warnings
cargo test --locked -p inkthread-core --tests --quiet
