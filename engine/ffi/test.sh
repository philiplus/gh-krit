#!/usr/bin/env bash
# Generates the bindings and runs a program that uses them: ./test.sh kotlin | swift
# Kotlin needs kotlinc and Java; mise.toml here has both. Swift needs swiftc.
# Set KRIT_TEST_TOKEN to let the Kotlin test read a repository on GitHub.
set -euo pipefail
cd "$(dirname "$0")"
lang=${1:?say kotlin or swift}
target=${CARGO_TARGET_DIR:-$(cd ../.. && pwd)/target}
out=$target/bindings/$lang
case $(uname) in Darwin) ext=dylib ;; *) ext=so ;; esac

cargo build --locked -p krit-ffi
rm -rf "$out" && mkdir -p "$out"
cargo run --locked -q -p krit-ffi --features bindgen --bin uniffi-bindgen -- \
  generate --library "$target/debug/libkrit_ffi.$ext" --language "$lang" --no-format --out-dir "$out"

case $lang in
  kotlin)
    jna=$target/jna-5.19.1.jar
    [ -f "$jna" ] || curl -fsSL -o "$jna" https://repo1.maven.org/maven2/net/java/dev/jna/jna/5.19.1/jna-5.19.1.jar
    echo "4fb141dd8ef6b0585ffceea4bc49602fbc6312fa977e2c488794ea3e6aafecae  $jna" | sha256sum -c --quiet
    kotlinc -nowarn -cp "$jna" -include-runtime -d "$out/test.jar" "$out/io" kotlin/Test.kt
    java --enable-native-access=ALL-UNNAMED -Djna.library.path="$target/debug" -cp "$out/test.jar:$jna" TestKt
    ;;
  swift)
    swiftc -o "$out/test" "$out/KritEngine.swift" swift/main.swift \
      -Xcc -fmodule-map-file="$out/KritEngineFFI.modulemap" -I "$out" -L "$target/debug" -lkrit_ffi
    LD_LIBRARY_PATH=$target/debug DYLD_LIBRARY_PATH=$target/debug "$out/test"
    ;;
esac
