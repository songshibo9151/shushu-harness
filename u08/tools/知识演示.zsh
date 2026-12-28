#!/bin/zsh
# 在不同的临时目录中模拟原文持有者和提问者，不触碰用户资料。
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
cd -- "${0:A:h:h}"
scratch="$(mktemp -d "${TMPDIR:-/tmp}/u08-question-XXXXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
mkdir "$scratch/持有方" "$scratch/提问方"
record="$scratch/持有方/原文"
t="$scratch/提问方"
export LC_ALL=en_US.UTF-8
./u 运行 knowledge/造样.u </dev/null >"$record"
[[ "$(stat -f %z "$record")" == 1048576 ]]
sid=$(./u 留存 knowledge/分级.u "$record" -o "$t/旧.uk")
print -r -- "第一问    1,048,576 条记录，留下 $(stat -f %z "$t/旧.uk") 字节知识卷。"
print "第二问    最近复位后有过超温吗？"
./u 借用 knowledge/是否报警.u "$t/旧.uk" "$sid" |tee "$t/报警"
grep -Fq '原始字节读取 0' "$t/报警"
./u 回放 knowledge/是否报警.u "$t/旧.uk" "$sid" |tee "$t/程序"
grep -Fq '初始正常 → 1' "$t/程序"
grep -Fq '初始报警 → 1' "$t/程序"
print "第三问    再问全程超温次数的奇偶。"
if ./u 借用 knowledge/新问题.u "$t/旧.uk" "$sid" >"$t/反例";then
  print -u2 "信息不足时不能说已经确定";exit 1
else
  rc=$?; [[ $rc == 67 ]]
fi
cat "$t/反例"
grep -Fq '补问 1 位' "$t/反例"
grep -Fq '? ?' "$t/反例"
aid=$(./u 补问 knowledge/新问题.u "$t/旧.uk" "$sid" "$record" -o "$t/补.ud")
print "持有方复看了原文，候选序号宽 1 位，带校验的补答实际占 $(stat -f %z "$t/补.ud") 字节。"
./u 回放 knowledge/新问题.u "$t/旧.uk" "$sid" "$t/补.ud" "$aid" |tee "$t/复盘"
grep -Fq '整段超温次数的奇偶    1' "$t/复盘"
nid=$(./u 转写 knowledge/新问题.u "$t/旧.uk" "$sid" "$t/补.ud" "$aid" -o "$t/新.uk")
direct=$(./u 留存 knowledge/新问题.u "$record" -o "$scratch/持有方/直接.uk")
cmp "$t/新.uk" "$scratch/持有方/直接.uk"
[[ "$nid" == "$direct" ]]
cp -X "$t/补.ud" "$t/错误.ud"
printf '\000' >>"$t/错误.ud"
if ./u 回放 knowledge/新问题.u "$t/旧.uk" "$sid" "$t/错误.ud" "$aid" >"$t/异常" 2>"$t/拒绝";then exit 1;else rc=$?; [[ $rc == 65 ]];fi
[[ ! -s "$t/异常" ]]
print "转写与重算得到完全相同的知识卷，错误补答被拒绝。"
