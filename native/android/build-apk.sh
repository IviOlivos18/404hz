#!/usr/bin/env sh
set -eu

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$here/.."

if ! command -v cargo-ndk >/dev/null 2>&1; then
    printf '%s\n' 'Falta cargo-ndk. Instálalo con cargo install cargo-ndk --locked.' >&2
    exit 1
fi
if ! command -v gradle >/dev/null 2>&1; then
    printf '%s\n' 'Falta Gradle. Usa Gradle 8.11.1 con JDK 17.' >&2
    exit 1
fi

cargo ndk -t arm64-v8a -t x86_64 --platform 26 \
    -o "$here/app/src/main/jniLibs" build --locked --release --lib
gradle -p "$here" :app:assembleRelease
printf '%s\n' "$here/app/build/outputs/apk/release/app-release.apk"
