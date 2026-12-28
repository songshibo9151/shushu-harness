#!/bin/zsh
# 只对固定的 0.8 记窗基体生成两种新内核。源码或 U08A 任一变化均拒绝。
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
(( $#==1 )) && [[ -n "$1" ]] || { print -u2 'tools/织存.zsh 新目录';exit 64; }
dst="${1:a}"
[[ ! -e "$dst" && ! -L "$dst" && -d "${dst:h}" ]] || exit 73
cd -- "${0:A:h:h}"
t="$(mktemp -d "${dst:h}/u08-generate-XXXXXXXX")"
trap 'rm -rf -- "$t"' EXIT
function fixed_store_body() {
  [[ "$(shasum -a 256 <"$1"|cut -c1-64)" == "$2" ]] || { print -u2 "记窗基体改变，不能套用旧证明"; exit 65; }
}
mkdir "$t/新"
cp -X shared/记窗.u "$t/源"
fixed_store_body "$t/源" 2f69e4511fc700396025ee1e3dab2aef3c581cb5be5e66ccd64a0b2c63fa0759
bin/uc <"$t/源" >"$t/原"
fixed_store_body "$t/原" ce591363ac53eb662e89490400d1d12e5861cef4f20ef96819065f8d7eb8a0e8
for name in 织存 验存;do ./u 编译 "family/$name.u" -o "$t/新/$name" >/dev/null; done
for name in 快记 密记;do
  {
    if [[ "$name" == 密记 ]];then printf D;fi
    cat "$t/原"
  } | "$t/新/织存" >"$t/后" 2>"$t/说明"
  cat "$t/原" "$t/后" | "$t/新/验存" >>"$t/说明"
  cat runtime/adapter.bin "$t/后"|bin/ul >"$t/新/$name"
  chmod 755 "$t/新/$name"
  codesign --sign - --identifier local.shushu.u08.histogram "$t/新/$name"
  codesign --verify --strict "$t/新/$name"
  n="$(stat -f %z "$t/后")"
  dd "if=$t/新/$name" bs=32768 skip=1 2>/dev/null | (head -c "$n";cat >/dev/null) | cmp - "$t/后"
  print -r -- "$name    $(shasum -a 256 <"$t/后"|cut -c1-64)"
  cat "$t/说明"
done
mv -n "$t/新" "$dst"
test ! -e "$t/新"
