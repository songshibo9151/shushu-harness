#!/bin/zsh
# 非同题借学。输入只有可信新题、旧卷和独立保管的旧卷标识。
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
root="${0:A:h:h}"
function usage_transfer() {
  print -u2 '用法  ./知行 借学 新题.问 旧.ug 旧标识 -o 新目录'
  print -u2 '      ./知行 核迁 新题.问 旧.ug 旧标识 新目录'
  exit 64
}
function transfer_unit() {
  if [[ -x "$root/bin/复用/$1" ]];then
    "$root/bin/复用/$1"
  elif [[ -f "$root/transfer/$1.u" ]];then
    "$root/u" 运行 "$root/transfer/$1.u"
  else
    "$root/u" 运行 "$root/induction/$1.u"
  fi
}
function transfer_pin() { shasum -a 256 <"$1"|cut -c1-64; }
op="${1:-}"
if [[ "$op" == 借学 ]];then
  (( $#==6 )) && [[ "$5" == -o && -n "$6" ]] || usage_transfer
  target="${6:a}"
  parent="${target:h}"
  [[ -d "$parent" && ! -L "$target" && ! -e "$target" ]] || { print -u2 '请给一个新目录。';exit 73; }
elif [[ "$op" == 核迁 ]];then
  (( $#==5 )) || usage_transfer
  target="${5:a}"
  parent="${TMPDIR:-/tmp}"
else usage_transfer;fi
[[ -f "$2" && -f "$3" ]] || exit 66
t="$(mktemp -d "$parent/u08-transfer-XXXXXXXX")"
trap 'rm -rf -- "$t"' EXIT
cp -X -- "$2" "$t/new.问"
cp -X -- "$3" "$t/old"
[[ "$(transfer_pin "$t/old")" == "$4" ]] || { print -u2 "旧卷与独立标识不符";exit 65; }
size="$(od -An -j5 -tu1 -N1 "$t/old")"
((size>0 && size<=32)) || exit 65
{ head -c "$((8+size*257))" "$t/old";cat "$t/old"; } | transfer_unit 验法 >"$t/old-proof"
transfer_unit 审题 <"$t/new.问"
{ cat "$t/new.问";print;cat "$root/induction/交题.u"; } >"$t/form.u"
"$root/u" 运行 "$t/form.u" </dev/null >"$t/q"
{ cat "$t/q";printf '\000'; } |transfer_unit 推演 >"$t/empty"
cat "$t/q" "$t/empty"|transfer_unit 验法 >"$t/template"
function transfer_specialize() {
  # 同状态数、同类映射的两类四位置题，生成省去不可能首问的专用程序。
  local result="$1" goal="$2" qbytes diff
  qbytes="$(stat -f %z "$t/q")"
  local -a fields
  fields=(空卷.ug 专用迁学.u 专用迁学 问策.ur 问策核证.txt 直迁.ua 直迁)
  local built=0
  if (( qbytes==8+size*257 ));then
    dd "if=$t/old" bs=1 skip=$((qbytes+64)) count=256 2>/dev/null >"$t/a"
    dd "if=$t/empty" bs=1 skip=$((qbytes+64)) count=256 2>/dev/null >"$t/b"
    if cmp -s "$t/a" "$t/b";then
      if transfer_unit 找问 <"$t/empty" >"$t/问策.ur" 2>"$t/问策核证.txt";then
        cat "$t/empty" "$t/问策.ur" | transfer_unit 验问 >>"$t/问策核证.txt"
        cat "$t/empty" "$t/问策.ur" | transfer_unit 写迁 >"$t/专用迁学.u"
        "$root/u" 编译 "$t/专用迁学.u" -o "$t/专用迁学" >/dev/null
        cat "$t/old" "$t/empty" | "$t/专用迁学" >"$t/special" 2>"$t/timer"
        cmp "$t/special" "$goal"
        cat "$t/empty" "$t/问策.ur"|transfer_unit 织迁 >"$t/直迁.ua" 2>>"$t/问策核证.txt"
        cat "$t/empty" "$t/问策.ur" "$t/直迁.ua"|transfer_unit 验速 >>"$t/问策核证.txt"
        cat "$root/runtime/adapter.bin" "$t/直迁.ua"|"$root/bin/ul" >"$t/直迁"
        chmod 700 "$t/直迁"
        codesign --sign - --identifier local.shushu.u08.transfer "$t/直迁"
        codesign --verify --strict "$t/直迁"
        local bytes="$(stat -f %z "$t/直迁.ua")"
        dd "if=$t/直迁" bs=32768 skip=1 2>/dev/null | (head -c "$bytes";cat >/dev/null) |cmp - "$t/直迁.ua"
        cat "$t/old" "$t/empty"|"$t/直迁" >"$t/fast" 2>"$t/timer2"
        cmp "$t/fast" "$goal"
        cp -X "$t/empty" "$t/空卷.ug"
        built=1
      else
        diff=$?
        if ((diff!=67));then cat "$t/问策核证.txt" >&2;exit "$diff";fi
      fi
    fi
  fi
  local item
  for item in $fields;do
    if ((built));then
      if [[ "$op" == 借学 ]]; then cp -X "$t/$item" "$result/$item"
      else cmp "$t/$item" "$result/$item";fi
    elif [[ -e "$result/$item" ]];then
      print -u2 '本题不适用专用程序。'
      exit 65
    fi
  done
  if ((built));then cat "$t/问策核证.txt";fi
}
if [[ "$op" == 核迁 ]];then
  "$root/创法" 核证 "$t/new.问" "$target" >"$t/new-proof"
  cat "$t/old" "$target/知识.ug"|transfer_unit 验迁 >"$t/receipt"
  cmp "$t/receipt" "$target/迁移核证.txt"
  transfer_specialize "$target" "$target/知识.ug"
  [[ "$4" == "$(cat "$target/来源标识.txt")" && "$(transfer_pin "$target/知识.ug")" == "$(cat "$target/标识.txt")" ]] || exit 65
  cat "$t/receipt"
  print '原题与新题分别通过核证，迁移与来源相符。'
  exit 0
fi
mkdir "$t/used"
if cat "$t/old" "$t/empty"|transfer_unit 迁学 >"$t/used/知识.ug" 2>"$t/time";then
  :
else
  rc=$?
  cat "$t/time" >&2
  exit "$rc"
fi
cat "$t/q" "$t/used/知识.ug"|transfer_unit 验法 >"$t/new-proof"
cat "$t/old" "$t/used/知识.ug"|transfer_unit 验迁 >"$t/receipt"
: >"$t/无新增"
# 再调用既有的推导器，对移入的完整频数重建证明与可执行物。两种构造须收敛。
out="$t/成果"
"$root/创法" 增学 "$t/new.问" "$t/used" "$t/无新增" -o "$out" >"$t/log"
cmp "$out/知识.ug" "$t/used/知识.ug"
transfer_specialize "$out" "$out/知识.ug"
cp -X "$t/receipt" "$out/迁移核证.txt"
print -r -- "$4" >"$out/来源标识.txt"
transfer_pin "$out/知识.ug" >"$out/标识.txt"
cat "$t/receipt" "$out/核证.txt"
print "知识卷 SHA-256    $(cat "$out/标识.txt")"
mv -n -- "$out" "$target"
test ! -e "$out"
print -r -- "已生成    $target"
