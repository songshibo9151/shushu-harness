#!/bin/zsh
# 通用有限状态题。需要接合两批时只读取已核对独立标识的两份知识卷。
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
root="${0:A:h:h}"
op="$1"
shift
function horizon_usage() {
  print -u2 "用法  ./知行 长忆 问题.问 记录.bin -o 新目录"
  print -u2 "      ./知行 续算 旧目录 记录.bin -o 新目录"
  print -u2 "      ./知行 接合 左目录 左标识 右目录 右标识 -o 新目录"
  print -u2 "      ./知行 重验 目录 原文.bin"
  print -u2 "      ./知行 查阅 目录 标识"
  exit 64
}
function horizon_digest() { shasum -a 256 <"$1" |cut -c1-64; }
function horizon_pinned() {
  cp -X -- "$1/知识.ut" "$3"
  [[ "$(horizon_digest "$3")" == "$2" ]] || { print -u2 "独立标识与长忆卷不符。";exit 65; }
}
function horizon_exec() {
  if [[ -x "$root/bin/复用/$1" ]];then
    "$root/bin/复用/$1"
  elif [[ "$1" == 审题 ]];then
    "$root/u" 运行 "$root/induction/$1.u"
  else
    "$root/u" 运行 "$root/horizon/$1.u"
  fi
}
function horizon_judge() {
  local mode="$1"; shift
  { print -n "$mode"; cat -- "$@"; } | horizon_exec 验界
}
function horizon_topic() {
  local bytes="$(od -An -j5 -tu1 -N1 "$1")"
  [[ -n "$bytes" ]] || exit 65
  (( bytes>0 && bytes<=32 )) || exit 65
  head -c "$((8+257*bytes))" "$1"
}
case "$op" in
  长忆|续算) (( $#==4 )) || horizon_usage; data="${2:a}" ;;
  继学) (( $#==5 )) || horizon_usage; data="${2:a}" ;;
  接合) (( $#==6 )) || horizon_usage ;;
  重验|查阅) (( $#==2 )) || horizon_usage ;;
  *) horizon_usage ;;
esac
parent="${TMPDIR:-/tmp}"
if [[ "$op" != 重验 && "$op" != 查阅 ]];then
  [[ "${argv[-2]}" == -o && -n "${argv[-1]}" ]] || horizon_usage
  dest="${argv[-1]:a}"
  parent="${dest:h}"
  [[ -d "$parent" && ! -e "$dest" && ! -L "$dest" ]] || { print -u2 "请给一个新目录";exit 73; }
fi
scratch="$(mktemp -d "$parent/u08-long-XXXXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
t="$scratch/new"
mkdir "$t"
if [[ "$op" == 查阅 ]];then
  horizon_pinned "${1:a}" "$2" "$scratch/saved"
  horizon_judge P "$scratch/saved"
  exit 0
fi
if [[ "$op" == 重验 ]];then
  [[ -f "$1/知识.ut" && -f "$2" ]] || exit 66
  cp -X -- "$1/知识.ut" "$scratch/saved"
  horizon_topic "$scratch/saved" | cmp - "$1/题.uq"
  horizon_judge R "$scratch/saved" "${2:a}" >"$scratch/replay"
  if [[ -f "$1/回执.bin" ]];then
    cmp "$scratch/replay" "$1/回执.bin"
    print "原题逐步复算通过，所有入口的作用和全部前缀答案相同。"
  else
    print "原题逐步复算通过，所有入口的作用相同。接合卷只保存整段作用。"
  fi
  exit 0
fi
if [[ "$op" == 接合 ]];then
  horizon_pinned "${1:a}" "$2" "$scratch/left"
  horizon_pinned "${3:a}" "$4" "$scratch/right"
  horizon_judge J "$scratch/left" "$scratch/right" >"$t/知识.ut"
  horizon_topic "$t/知识.ut" >"$t/题.uq"
  printf '%s\n%s\n' "$2" "$4" >"$t/左右标识.txt"
  print "已按左后接右的次序合成，未读取原文。接合卷只给出整段作用。"
else
  [[ -f "$data" && -r "$data" ]] || exit 66
  cp -cX -- "$data" "$scratch/raw" 2>/dev/null || cp -X -- "$data" "$scratch/raw"
  if [[ "$op" != 续算 ]];then
    [[ -f "$1" ]] || exit 66
    cp -X -- "$1" "$t/题目.问"
    horizon_exec 审题 <"$t/题目.问"
    { cat "$t/题目.问";print;cat "$root/induction/交题.u"; } >"$scratch/declare.u"
    "$root/u" 运行 "$scratch/declare.u" </dev/null >"$t/题.uq"
  fi
  if [[ "$op" == 长忆 ]];then
    horizon_exec 探界 <"$t/题.uq" >"$scratch/n"
  else
    old="${1:a}"
    if [[ "$op" == 继学 ]];then old="${3:a}";fi
    if [[ "$op" == 续算 ]];then cp -X -- "$old/题.uq" "$t/题.uq";fi
    # 不执行旧目录中的程序，也不依赖旧的整段答案。新批从题定起态开始。
    horizon_judge D "$old/知识.ut" >"$scratch/n"
    horizon_topic "$scratch/n" | cmp - "$t/题.uq" || { print -u2 "题目不同，停止复用。";exit 65; }
  fi
  horizon_judge V "$scratch/n" >"$scratch/proof"
  optimized=0
  if { printf Z;cat "$scratch/n"; } | horizon_exec 织流 >"$t/并行.ua" 2>"$t/推导.txt";then
    cat "$scratch/n" "$t/并行.ua" |horizon_exec 验流 >"$t/机码核证.txt"
    cat "$root/runtime/adapter.bin" "$t/并行.ua" |"$root/bin/ul" >"$t/并行"
    chmod 755 "$t/并行"
    codesign --sign - --identifier local.shushu.u08.stream "$t/并行"
    codesign --verify --strict "$t/并行"
    bytes="$(stat -f %z "$t/并行.ua")"
    dd "if=$t/并行" bs=32768 skip=1 2>/dev/null |(head -c "$bytes";cat >/dev/null)| cmp - "$t/并行.ua"
    "$t/并行" <"$scratch/raw" >"$t/回执.bin" 2>"$t/知识.ut"
    optimized=1
    cat "$t/机码核证.txt"
  else
    rc=$?
    if ((rc!=67));then cat "$t/推导.txt" >&2;exit "$rc";fi
    rm "$t/并行.ua"
  fi
  cat "$t/推导.txt"
  if (( ! optimized ));then
    cat "$scratch/n" "$scratch/raw" | horizon_exec 带走 >"$t/回执.bin" 2>"$t/知识.ut"
  fi
  head -c "$(stat -f %z "$scratch/n")" "$t/知识.ut" | cmp - "$scratch/n"
  horizon_judge R "$t/知识.ut" "$scratch/raw" | cmp - "$t/回执.bin"
  horizon_digest "$scratch/raw" >"$t/输入.sha256"
  print "本批 $(stat -f %z "$t/回执.bin") 个前缀和全部入口的作用已按原题复核。"
fi
horizon_judge P "$t/知识.ut" >"$t/核证.txt"
cat "$t/核证.txt"
id="$(horizon_digest "$t/知识.ut")"
print -r -- "$id" >"$t/标识.txt"
mv -n -- "$t" "$dest"
test ! -e "$t"
print -r -- "新目录    $dest"
print -r -- "长忆卷 SHA-256    $id"
