#!/bin/zsh
# 接合时移走两份原文，重验时再给整段记录。
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
cd -- "${0:A:h:h}"
t="$(mktemp -d "${TMPDIR:-/tmp}/u08-echo-XXXXXXXX")"
trap 'rm -rf -- "$t"' EXIT
printf '\001\000\000' >"$t/甲"
printf '\002\000\000\002' >"$t/乙"
./知行 horizon/回声.问 "$t/甲" -o "$t/左"
./知行 续算 "$t/左" "$t/乙" -o "$t/右"
[[ -x "$t/左/并行" && -s "$t/右/机码核证.txt" ]]
a=$(cat "$t/左/标识.txt")
b=$(cat "$t/右/标识.txt")
cat "$t/甲" "$t/乙" >"$t/整段"
rm -- "$t/甲" "$t/乙"
# 这里只演示本地新建的卷。跨机器时标识应另行可信传递。
./知行 接合 "$t/左" "$a" "$t/右" "$b" -o "$t/合"
./知行 接合 "$t/右" "$b" "$t/左" "$a" -o "$t/反"
grep -Fq '最终答案 0' "$t/左/核证.txt"
grep -Fq '最终答案 0' "$t/右/核证.txt"
grep -Fq '最终答案 1' "$t/合/核证.txt"
grep -Fq '最终答案 0' "$t/反/核证.txt"
./知行 重验 "$t/合" "$t/整段"
"$t/左/并行" <"$t/整段" >"$t/全" 2>"$t/全卷"
printf '\000\000\000\000\001\000\000\001' | cmp - "$t/全"
cmp "$t/全卷" "$t/合/知识.ut"
print '左段 0，右段 0，左接右得 1，右接左得 0。并行算法的整卷与正向接合完全相同。'
