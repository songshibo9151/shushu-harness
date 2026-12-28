#!/bin/zsh
# A new directory receives every intermediate file. Existing programs stay intact.
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
root="${0:A:h:h}"
mode="${1:-native}"
out="${2:-}"
if [[ -n "$out" ]]; then
  out="${out:a}"
  mkdir -- "$out"
else
  out="$(mktemp -d "${TMPDIR:-/tmp}/u08-self-XXXXXXXX")"
  trap 'rm -rf -- "$out"' EXIT
fi
cd -- "$root"
if [[ "$mode" == cold ]]; then
  adapter="$out/adapter.bin"
  tools/base.zsh "$adapter"
  if [[ ! -f runtime/adapter.bin ]]; then
    print "起步目录没有预编译的系统接口，已从 darwin.s 重新生成"
  elif cmp -s "$adapter" runtime/adapter.bin; then
    print "系统接口与随包文件一致"
  else
    print "本机重建的系统接口与随包文件不同，本次全程使用重建版本"
  fi
  pass=1
elif [[ "$mode" == native ]]; then
  adapter="$root/runtime/adapter.bin"
  pass=2
else
  exit 64
fi
while (( pass <= 3 )); do
  dir="$out/$pass"
  mkdir -- "$dir"
  if (( pass == 1 )); then
    compiler=(/usr/bin/python3 -B bootstrap/seed.py 编译器)
    linker=(/usr/bin/python3 -B bootstrap/seed.py 成器)
  elif (( pass == 2 )) && [[ "$mode" == native ]]; then
    compiler=("$root/bin/uc")
    linker=("$root/bin/ul")
  else
    prev="$out/$((pass-1))"
    compiler=("$prev/uc")
    linker=("$prev/ul")
  fi
  for tool in uc ul uv; do
    case "$tool" in
      uc) unit=编译器 ;;
      ul) unit=成器 ;;
      uv)
        if (( pass == 1 )); then continue; fi
        unit=验谱 ;;
    esac
    "${compiler[@]}" <"src/$unit.u" >"$dir/$tool.leaf"
    cat "$adapter" "$dir/$tool.leaf" | "${linker[@]}" >"$dir/$tool.macho"
    cp -X "$dir/$tool.macho" "$dir/$tool"
    chmod 755 "$dir/$tool"
    codesign --sign - --identifier "local.shushu.u08.$tool" "$dir/$tool"
    codesign --verify --strict "$dir/$tool"
    if [[ -n "${prev:-}" && -f "$prev/$tool" ]]; then
      cmp "$prev/$tool.leaf" "$dir/$tool.leaf"
      cmp "$prev/$tool.macho" "$dir/$tool.macho"
      cmp "$prev/$tool" "$dir/$tool"
    fi
    print -n "第 $pass 代 $unit    "
    shasum -a 256 "$dir/$tool" | cut -d' ' -f1
  done
  (( pass += 1 ))
done
if [[ "$mode" == native ]]; then
  for tool in uc ul uv; do
    if ! cmp -s "bin/$tool" "$out/3/$tool"; then
      print -u2 "本机签名字节或代码与随包版本不同，正在核对原始 U 机码"
      bytes=$(stat -f '%z' "$out/3/$tool.leaf")
      dd "if=bin/$tool" bs=32768 skip=1 2>/dev/null | (head -c "$bytes"; cat >/dev/null) > "$out/$tool.original"
      cmp "$out/$tool.original" "$out/3/$tool.leaf"
    fi
  done
fi
print "两次原生生成的 U 机码、可执行文件与签名逐字节一致"
