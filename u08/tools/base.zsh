#!/bin/zsh
# Rebuild the adapter only. The usual U build path does not call this script.
set -euo pipefail
cd -- "${0:A:h:h}"
out="${1:-build/adapter.bin}"
mkdir -p build
scratch="$(mktemp -d "$PWD/build/adapter-XXXXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
xcrun as -arch arm64 -mmacosx-version-min=13.0 runtime/darwin.s -o "$scratch/adapter.o"
xcrun ld -o "$scratch/adapter" -arch arm64 -no_uuid -no_adhoc_codesign \
  -platform_version macos 13.0 13.0 -headerpad 0x200 -syslibroot "$(xcrun --sdk macosx --show-sdk-path)" \
  -lSystem -segprot __ULEAF rx rx -x -S "$scratch/adapter.o"
cp -X "$scratch/adapter" "$out"
chmod 644 "$out"
