#!/bin/sh
# No external API or account. Cargo may fetch locked crates on first use.
set -eu
cd "$(dirname "$0")/.."
: "${CARGO_TARGET_DIR:=$PWD/target}"
case "$CARGO_TARGET_DIR" in /*) ;; *) CARGO_TARGET_DIR="$PWD/$CARGO_TARGET_DIR" ;; esac
export CARGO_TARGET_DIR
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
cargo test --workspace --doc --locked
cargo build --workspace --bins --locked
cargo run -q --locked -p ulang --example lab > "$work/lab.js"
cmp "$work/lab.js" docs/lab-data.js
cmp experiments/01-handoff/index.html docs/handoff.html
cmp llms.txt docs/llms.txt
cargo run -q --locked --example agent_index -- text > "$work/collected"
cargo run -q --locked --example agent_index -- catalog > "$work/catalog-public"
cmp "$work/collected" docs/llms-full.txt
cmp "$work/catalog-public" docs/agent-manifest.json
export ULANG="$CARGO_TARGET_DIR/debug/ulang"
(cd experiments/01-handoff && sh replay-u.sh)
cargo run -q --locked --example handoff > "$work/reference"
cmp "$work/reference" experiments/01-handoff/evidence/reference.txt
"$CARGO_TARGET_DIR/debug/shushu" demo > "$work/demo"
cmp "$work/demo" samples/demo.expected.json
cargo run -q --locked --example host > "$work/host"
cmp "$work/host" samples/host.expected.json
cargo run -q --locked --example orchestrate -- --reference > "$work/choices"
cmp "$work/choices" samples/u08-choices.txt
cargo run -q --locked --example orchestrate -- --web > "$work/relay"
cmp "$work/relay" docs/relay-data.js
cargo run -q --locked --example orchestrate -- --case 1111 --accept > "$work/trace"
cmp "$work/trace" samples/orchestration.json
if cargo run --locked -q --example orchestrate -- --no-witness > "$work/no-witness" 2> "$work/message"; then
  echo 'Expected the host to stop without a distinct witness' >&2
  exit 1
else
  [ "$?" = 3 ]
fi
test ! -s "$work/no-witness"
grep -qx 'no distinct producer and witness' "$work/message"
"$CARGO_TARGET_DIR/debug/shushu" catalog > "$work/catalog"
"$CARGO_TARGET_DIR/debug/shushu" policy > "$work/policy"
cmp "$work/policy" samples/policy.expected.json
"$CARGO_TARGET_DIR/debug/recall" < samples/room.json
if [ "${1:-}" = "--study" ]; then
  cargo build --release --locked -p ulang --bins
  cargo run -q --locked --release -p ulang --example study > "$work/current.csv"
  cmp experiments/04-transfer/results.csv "$work/current.csv"
fi
printf '%s\n' 'Checks passed.'
