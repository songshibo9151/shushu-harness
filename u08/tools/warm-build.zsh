#!/bin/zsh
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
if (( $#!=1 )); then print -u2 "tools/warm-build.zsh 新目录";exit 64;fi
out="${1:a}"
mkdir -- "$out"
cd -- "${0:A:h:h}"
for unit in induction/{审题,验法,写法}.u tools/{续算,复量}.u horizon/{探界,验界,带走,织流,验流}.u transfer/{迁学,验迁,找问,验问,写迁,织迁,验速}.u induction/推演.u;do
  ./u 编译 "$unit" -o "$out/${unit:t:r}"
done
