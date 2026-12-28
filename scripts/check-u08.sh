#!/bin/sh
# Only run trusted local sources. The native and portable paths share no compiler.
set -eu
cd "$(dirname "$0")/.."
if [ "$(uname -s)/$(uname -m)" != Darwin/arm64 ]; then
    echo 'Native replay requires macOS on Apple Silicon. Portable replay uses sh scripts/check.sh.' >&2
    exit 69
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
./u08/build.zsh "$work/U"
"$work/U/u" 验证
"$work/U/u" 运行 "$work/U/examples/今天的选择.u" </dev/null > "$work/native"
cmp "$work/native" samples/u08-choices.txt
cargo run --locked -q --example orchestrate -- --reference > "$work/portable"
cmp "$work/native" "$work/portable"
echo 'Both U versions agree for 24 synthetic cases, including two decisions per case.'
