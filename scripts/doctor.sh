#!/usr/bin/env bash
# Prints the state of your build environment. Run it and paste the whole output
# into the conversation. It changes nothing and needs no network.
set -u
line() { printf '%-28s %s\n' "$1" "$2"; }
ver() { command -v "$1" >/dev/null 2>&1 && { "$@" 2>&1 | head -1; } || echo "NOT FOUND"; }

echo "== system"
line "os" "$( (. /etc/os-release 2>/dev/null && echo "$PRETTY_NAME") || uname -sr )"
line "arch" "$(uname -m)"
line "ram" "$(awk '/MemTotal/ {printf "%.1f GB", $2/1048576}' /proc/meminfo 2>/dev/null || echo unknown)"
echo "== rust"
line "rustc" "$(ver rustc --version)"
line "cargo" "$(ver cargo --version)"
line "rustup" "$(ver rustup --version)"
if command -v rustup >/dev/null 2>&1; then
  line "installed targets" "$(rustup target list --installed 2>/dev/null | tr '\n' ' ')"
else
  line "installed targets" "(no rustup: Android targets cannot be added; install rustup)"
fi
line "cargo-ndk" "$(ver cargo ndk --version)"
echo "== android"
line "ANDROID_HOME" "${ANDROID_HOME:-unset}"
line "ANDROID_NDK_HOME" "${ANDROID_NDK_HOME:-unset}"
if [ -n "${ANDROID_HOME:-}" ] && [ -d "$ANDROID_HOME/ndk" ]; then line "ndk versions" "$(ls "$ANDROID_HOME/ndk" | tr '\n' ' ')"; fi
if [ -n "${ANDROID_HOME:-}" ] && [ -d "$ANDROID_HOME/platforms" ]; then line "sdk platforms" "$(ls "$ANDROID_HOME/platforms" | tr '\n' ' ')"; fi
line "java" "$(ver java -version)"
line "adb" "$(ver adb --version)"
echo "== tools used by tests"
line "tesseract" "$(ver tesseract --version)"
line "tesseract languages" "$(tesseract --list-langs 2>/dev/null | tail -n +2 | tr '\n' ' ')"
line "pdftotext" "$(command -v pdftotext >/dev/null 2>&1 && { pdftotext -v 2>&1 | head -1; } || echo "NOT FOUND")"
line "unzip" "$(command -v unzip >/dev/null 2>&1 && { unzip -v 2>&1 | head -1; } || echo "NOT FOUND")"
for t in qpdf pandoc soffice python3; do line "$t" "$(ver "$t" --version)"; done
