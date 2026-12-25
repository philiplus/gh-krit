#!/usr/bin/env bash
# Builds the engine for Android and generates its Kotlin code. Gradle runs this; see app/build.gradle.kts.
#   ./engine.sh <folder for the libraries> <folder for the Kotlin code>
set -euo pipefail
libs=$1 code=$2
cd "$(dirname "$0")/../.."
target=${CARGO_TARGET_DIR:-$PWD/target}

rm -rf "$libs" "$code" && mkdir -p "$libs" "$code"
for abi in arm64-v8a:aarch64 x86_64:x86_64; do
  cargo ndk -t "${abi%:*}" --platform 26 build --locked --release -p krit-ffi
  mkdir -p "$libs/${abi%:*}"
  cp "$target/${abi#*:}-linux-android/release/libkrit_ffi.so" "$libs/${abi%:*}/"
done
cargo run --locked -q -p krit-ffi --features bindgen --bin uniffi-bindgen -- \
  generate --library "$target/x86_64-linux-android/release/libkrit_ffi.so" --language kotlin --no-format --out-dir "$code"
