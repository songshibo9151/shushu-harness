#!/bin/zsh
# Make a stand-alone CLI workspace from the public text files. Never overwrite a build.
set -euo pipefail
umask 077
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
if [[ "$(uname -s)/$(uname -m)" != Darwin/arm64 ]]; then
  print -u2 'U 0.8 needs Apple Silicon macOS and the Xcode Command Line Tools.'
  exit 69
fi
if (( $# != 1 )) || [[ -z "$1" ]]; then
  print -u2 'Usage: ./build.zsh NEW_DIRECTORY'
  exit 64
fi
dst="${1:a}"
if [[ -e "$dst" || -L "$dst" || ! -d "${dst:h}" ]]; then
  print -u2 'Choose a new directory inside an existing parent.'
  exit 73
fi
cd -- "${0:A:h}"
tmp="$(mktemp -d "${dst:h}/u08-build-XXXXXXXX")"
trap 'rm -rf -- "$tmp"' EXIT
fresh="$tmp/U"
files=(u 知行 创法 共学 再算 bootstrap/seed.py runtime/darwin.s src/*.u
       tools/*.zsh tools/*.u tests/*.u examples/*.u knowledge/*.u perf/任务/*.u
       induction/*.u induction/problems/*.问 horizon/*.u horizon/*.问
       transfer/*.u shared/*.u shared/*.问 family/*.u)
for file in "${files[@]}"; do
  [[ -f "$file" && ! -L "$file" ]] || exit 66
  mkdir -p -- "$fresh/${file:h}"
  cp -X -- "$file" "$fresh/$file"
done
cd -- "$fresh"
[[ ! -e bin && ! -e runtime/adapter.bin ]]
print "Starting from ${#files} source files. No installed U required."
/usr/bin/env -i HOME="$HOME" LANG=en_US.UTF-8 PATH="$PATH" /bin/zsh -f tools/self.zsh cold "$tmp/stages"
mkdir -p bin/共学
cp -X "$tmp/stages/adapter.bin" runtime/adapter.bin
cp -X "$tmp/stages/3/"{uc,ul,uv} bin/
tools/warm-build.zsh bin/复用
for file in shared/*.u; do ./u 编译 "$file" -o "bin/共学/${file:t:r}"; done
./u 编译 family/制窗.u -o bin/制窗
tools/织存.zsh bin/存法
units=(bin/**/*(.))
(( ${#units} == 32 )) || { print -u2 'Unexpected executable count'; exit 65; }
for file in "${units[@]}"; do
  [[ -x "$file" ]]
  codesign --verify --strict "$file"
done
./u 运行 examples/初见.u </dev/null
cd -- "${dst:h}"
[[ ! -e "$dst" && ! -L "$dst" ]] || exit 73
mv -n -- "$fresh" "$dst"
[[ ! -e "$fresh" ]]
print -r -- "Built 32 U tools in $dst"
