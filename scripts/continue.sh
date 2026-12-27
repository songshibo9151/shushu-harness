#!/bin/sh
# A local exercise with no model or external IO. It never runs a side effect.
set -eu
cd "$(dirname "$0")/.."
cargo build --locked -q -p shushu
tool="${CARGO_TARGET_DIR:-target}/debug/shushu"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
log="$dir/demo.journal"
head=root
# Simulate a trusted host using the known role sequence in this fixture.
# Never let an untrusted author's JSON choose which authority to run as.
n=0
while IFS= read -r row; do
    n=$((n+1))
    case "$n" in
        1|8|10|12|13|14|15) via=human ;;
        5|7) via=witness ;;
        *) via=agent ;;
    esac
    result=$(printf '%s\n' "$row" | "$tool" append "$log" "$head" "$via")
    head=$(printf '%s' "$result" | sed -n 's/.*"head":"\([0-9a-f]*\)".*/\1/p')
    [ "${#head}" = 64 ]
    if [ "$n" = 2 ]; then "$tool" replay "$log" "$head"; fi
    if [ "$n" = 14 ]; then cp "$log" "$dir/old.journal"; fi
done < samples/journey.jsonl
[ "$n" = 15 ]
"$tool" recall "$log" "$head" 16 delivery --ideas
if "$tool" append "$log" "$head" agent < samples/denied.json 2>"$dir/error"; then exit 1; fi
grep "invalid authority" "$dir/error"
if "$tool" replay "$dir/old.journal" "$head" 2>"$dir/error"; then exit 1; fi
grep "head mismatch" "$dir/error"
"$tool" replay "$log" "$head"
echo 'Verified resume, revocation and stale-backup rejection.'
