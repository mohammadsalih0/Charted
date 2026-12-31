#!/bin/sh
# Removes the leftover Tesseract 5.5.0 source and build folders.
set -eu
cd "$(dirname "$0")/.."
for d in target/native/tesseract target/native/build/tess-arm64-v8a target/native/build/tess-x86_64; do
  if [ -d "$d" ]; then
    du -sh "$d"
    rm -rf "$d"
    echo "removed $d"
  fi
done
