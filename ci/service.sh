set -euo pipefail
packages=(-p inkthread-application -p inkthread-storage-sqlite -p inkthread-server)
cargo clippy --locked "${packages[@]}" --all-targets -- -D warnings
cargo test --locked "${packages[@]}" --tests --quiet
cargo build --locked -p inkthread-server
python3 -B tests/service.py target/debug/inkthread-server
