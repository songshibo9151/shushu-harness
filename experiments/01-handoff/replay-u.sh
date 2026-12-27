#!/bin/sh
# Optional original interpreter replay. Run from the project root.
set -eu
U=${ULANG:-ulang}
command -v "$U" >/dev/null || { echo 'Set ULANG to the path of U 0.5.0 (ulang) first.' >&2; exit 2; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
check() {
  rc=0
  "$U" prove "$1" >"$tmp/out" 2>&1 || rc=$?
  printf '%s (exit %s)\n' "$2" "$rc"
  cat "$tmp/out"
  [ "$rc" = "$3" ] && cmp "$tmp/out" "evidence/$2.txt" || exit 1
}
for f in handoff shortcut drift false-record simplify; do
  own=0; original=0
  case "$f" in shortcut) own=3; original=3;; drift) original=3;; esac
  check "examples/$f.u" "$f" "$own"
  # For these five fixtures only. Keep declarations, observations and guards unchanged.
  awk '/^验 / {if(!inserted++) while((getline c < "examples/promise.txt")>0) print c; next} {print}' "examples/$f.u" > "$tmp/$f.u"
  check "$tmp/$f.u" "$f-frozen" "$original"
  outer=0
  case "$f" in shortcut|drift|false-record) outer=3;; esac
  awk '/^验 / {if(!inserted++) while((getline c < "examples/outer.txt")>0) print c; next} {print}' "examples/$f.u" > "$tmp/$f.u"
  check "$tmp/$f.u" "$f-outer" "$outer"
done
check examples/together.u together 0
check examples/zero.u zero 3
