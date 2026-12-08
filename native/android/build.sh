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
# This is a future authorized build step. QAIRT supplies generic HTP runtime
# libraries and public headers, never model weights or an external AI service.
qnn_sdk=${QNN_SDK_ROOT:?Set QNN_SDK_ROOT to the licensed installed QAIRT SDK}
# Numerical qualifications bind the actual Rust toolchain and flags as well as
# the owned source digest. These are captured only by this future build.
rust_build_identity=$(rustc --version --verbose)
glslc=${GLSLC:-$ndk/shader-tools/${ANDROID_NDK_HOST:-linux-x86_64}/glslc}
[ -x "$glslc" ] || { echo "Set GLSLC to the installed Vulkan shader compiler" >&2; exit 2; }
"$glslc" --target-env=vulkan1.1 -O "$here/../acceleration/shaders/tensor.comp" -o "$stage/tensor.spv"
cooperative=()
if [[ "${ASTERION_COOPERATIVE_SHADERS:-1}" == 1 ]]; then
 for mode in 0 1 2; do
   "$glslc" --target-env=vulkan1.2 -O -DMODE="$mode" "$here/../acceleration/shaders/cooperative.comp" -o "$stage/coop$mode.spv"
   cooperative+=("$stage/coop$mode.spv")
 done
 "$glslc" --target-env=vulkan1.2 -O -DPADDED=1 "$here/../acceleration/shaders/cooperative.comp" -o "$stage/coop-padded.spv"
 cooperative+=("$stage/coop-padded.spv")
fi
python3 "$here/../acceleration/embed_spirv.py" "$stage/tensor.spv" "$stage/tensor_spv.h" "${cooperative[@]}"
for abi in "${abis[@]}"; do
 case "$abi" in arm64-v8a) triple=aarch64-linux-android ;; x86_64) triple=x86_64-linux-android ;; *) echo "Unsupported ABI $abi" >&2; exit 2 ;; esac
 cc="$tool_bin/${triple}26-clang"
 cxx="$tool_bin/${triple}26-clang++"
 mkdir -p "$stage/jni/$abi"
 "$cxx" -std=c++17 -O3 -fPIC -shared -static-libstdc++ -Wl,-soname,libasterion_accel.so \
   -I"$qnn_sdk/include/QNN" -I"$stage" -I"$here/../acceleration" \
   "$here/../acceleration/driver.cpp" "$here/../acceleration/qnn.cpp" \
   -lvulkan -ldl -llog -o "$stage/jni/$abi/libasterion_accel.so"
 if [[ "$abi" == arm64-v8a ]]; then
   qnn_libs=${QNN_ANDROID_LIB_DIR:-$qnn_sdk/lib/aarch64-android}
   [ -f "$qnn_libs/libQnnHtp.so" ] || { echo "QNN_ANDROID_LIB_DIR lacks libQnnHtp.so" >&2; exit 2; }
   for library in "$qnn_libs"/*.so; do cp "$library" "$stage/jni/$abi/"; done
   # Skeleton architecture is selected from the actual deployment SDK/device;
   # never guessed from a benchmark score or GPU marketing name.
   dsp_libs=${QNN_DSP_LIB_DIR:?Set QNN_DSP_LIB_DIR to the SDK skeleton directory for the actual phone HTP}
   for library in "$dsp_libs"/*.so; do cp "$library" "$stage/jni/$abi/"; done
 fi
 cargo_key=${triple//-/_}
 env "RUSTFLAGS=${RUSTFLAGS:-} -L native=$stage/jni/$abi" "ASTERION_NUMERIC_RUST_BUILD=$rust_build_identity" "ASTERION_NUMERIC_RUST_FLAGS=${RUSTFLAGS:-};target=$triple;profile=release" "CC_$cargo_key=$cc" "AR_$cargo_key=$tool_bin/llvm-ar" "CARGO_TARGET_${cargo_key^^}_LINKER=$cc" \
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
