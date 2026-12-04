#!/usr/bin/env bash
# Build the native runtime AAR using the installed Android NDK, Android platform and JDK.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
ndk=${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to an installed NDK}
jar_file=${ANDROID_JAR:-${ANDROID_HOME:-}/platforms/android-35/android.jar}
out=${1:-"$here/build"}
shift || true
mkdir -p "$out"; out=$(cd "$out" && pwd)
stage=$(mktemp -d "$out/stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
abis=("$@")
if (( ${#abis[@]} == 0 )); then abis=(arm64-v8a x86_64); fi
tool_bin="$ndk/toolchains/llvm/prebuilt/${ANDROID_NDK_HOST:-linux-x86_64}/bin"
for abi in "${abis[@]}"; do
 case "$abi" in arm64-v8a) triple=aarch64-linux-android ;; x86_64) triple=x86_64-linux-android ;; *) echo "Unsupported ABI $abi" >&2; exit 2 ;; esac
 cc="$tool_bin/${triple}26-clang"
 cargo_key=${triple//-/_}
 env "CC_$cargo_key=$cc" "AR_$cargo_key=$tool_bin/llvm-ar" "CARGO_TARGET_${cargo_key^^}_LINKER=$cc" \
   cargo build --locked --release --lib --target "$triple" --manifest-path "$here/../Cargo.toml"
 mkdir -p "$stage/jni/$abi"
 cp "${CARGO_TARGET_DIR:-$here/../target}/$triple/release/libasterion_store.so" "$stage/jni/$abi/"
 "$tool_bin/llvm-strip" --strip-unneeded "$stage/jni/$abi/libasterion_store.so"
done
mkdir -p "$stage/classes"
javac -source 8 -target 8 -classpath "$jar_file" -d "$stage/classes" "$here"/src/org/asterion/runtime/*.java
(cd "$stage/classes" && jar cf "$stage/classes.jar" .)
cp "$here/AndroidManifest.xml" "$stage/"
(cd "$stage" && jar cf "$stage/sdk.aar" AndroidManifest.xml classes.jar jni)
mv "$stage/sdk.aar" "$out/asterion-runtime.aar"
