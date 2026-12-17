set -euo pipefail
bash ci/build-web.sh release
cargo build --locked --release -p inkthread-server
mkdir -p artifacts
cp target/release/inkthread-server artifacts/inkthread
python3 -B tests/service.py artifacts/inkthread
python3 -B tests/mcp_client.py artifacts/inkthread
python3 -B tests/recovery.py artifacts/inkthread
python3 -B tests/browser.py artifacts/inkthread
(cd artifacts && sha256sum inkthread > SHA256SUMS)
