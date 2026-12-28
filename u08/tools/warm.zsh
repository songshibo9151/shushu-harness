#!/bin/zsh
# 续算时只把旧卷作为数据，旧目录的脚本和二进制均不执行。
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
root="${0:A:h:h}"
if (( $#!=4 )) || [[ "$3" != -o || -z "$4" ]]; then print -u2 "用法  ./知行 续算 旧目录 新记录.bin -o 新目录";exit 64;fi
prior="${1:a}"
record="${2:a}"
dest="${4:a}"
[[ -r "$record" && -f "$record" && -f "$prior/题.uq" && -f "$prior/知识.ug" ]] || { print -u2 "缺少题、知识卷或本批记录";exit 66; }
[[ -d "${dest:h}" && ! -e "$dest" && ! -L "$dest" ]] || { print -u2 "请选择已有父目录下的新目录"; exit 73; }
tmp="$(mktemp -d "${dest:h}/u08-next-XXXXXXXX")"
trap 'rm -rf -- "$tmp"' EXIT
t="$tmp/out"
mkdir "$t"
cp -X -- "$prior/题.uq" "$t/题.uq"
cp -X -- "$prior/知识.ug" "$tmp/旧"
qbytes="$(stat -f %z "$t/题.uq")"
(( qbytes>=265 && qbytes<=8232 )) || exit 65
declared="$(od -An -j5 -N1 -tu1 "$t/题.uq")"
(( 8+257*declared==qbytes )) || exit 65
head -c "$qbytes" "$tmp/旧" | cmp - "$t/题.uq" || exit 65
function warm_tool() {
  if [[ -x "$root/bin/复用/$1" ]]; then
    "$root/bin/复用/$1"
  elif [[ -f "$root/tools/$1.u" ]]; then
    "$root/u" 运行 "$root/tools/$1.u"
  else
    "$root/u" 运行 "$root/induction/$1.u"
  fi
}
cat "$t/题.uq" "$tmp/旧" | warm_tool 验法 >"$tmp/前证"
if ! { cat "$tmp/旧" "$record" | warm_tool 续算 >"$t/回执.bin" 2>"$t/知识.ug"; };then
  print -u2 "续算中止。请检查输入和累计窗口上限。未交付本批。";exit 65
fi
cat "$t/题.uq" "$t/知识.ug" | warm_tool 验法 >"$t/核证.txt"
cat "$tmp/旧" "$t/知识.ug" | warm_tool 复量 >"$t/同权读取.txt"
warm_tool 写法 <"$t/知识.ug" >"$t/问答.u"
"$root/bin/uc" <"$t/问答.u" >/dev/null
read -r prev now mass <"$t/同权读取.txt"
amount="$(stat -f %z "$t/回执.bin")"
print "单遍续算，产生 $amount 个前缀答案。首个字节是空前缀。"
print "按同样的 $mass 份权重，原树读取 $prev 次，新树读取 $now 次。"
cat "$t/核证.txt"
shasum -a 256 <"$t/知识.ug" |cut -c1-64 >"$t/标识.txt"
print "知识卷 SHA-256    $(cat "$t/标识.txt")"
mv -n -- "$t" "$dest"
test ! -e "$t"
print -r -- "已核证并留存    $dest"
