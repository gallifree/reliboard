#!/usr/bin/env bash
# Builds the Rust library for Android. Gradle runs this before the application.
set -euo pipefail
cd "$(dirname "$0")"

target=aarch64-linux-android
api=30

sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}
if [[ -z $sdk && -f android/local.properties ]]; then
    sdk=$(sed -n 's/^sdk\.dir=//p' android/local.properties)
fi
ndk=${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}
if [[ -z $ndk && -d $sdk/ndk ]]; then
    ndk=$sdk/ndk/$(ls "$sdk/ndk" | sort -V | tail -n 1)
fi
if [[ ! -d $ndk ]]; then
    echo "No Android NDK found: set ANDROID_HOME or ANDROID_NDK_HOME." >&2
    exit 1
fi

prebuilt=$(echo "$ndk"/toolchains/llvm/prebuilt/*)
if [[ $(uname -sm) == "Linux aarch64" ]]; then
    # There is no NDK for this host: use its own clang with the NDK's libraries.
    llvm=${HOST_LLVM:-$(ls -d /usr/lib/llvm/* | sort -V | tail -n 1)/bin}
    resources=$(ls -d "$prebuilt"/lib/clang/* | sort -V | tail -n 1)
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$llvm/clang
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=--target=$target$api \
-C link-arg=--sysroot=$prebuilt/sysroot -C link-arg=-fuse-ld=lld -C link-arg=-resource-dir=$resources \
-C link-arg=-L$resources/lib/linux/aarch64 -C link-arg=-Wl,-z,max-page-size=16384"
else
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$prebuilt/bin/$target$api-clang
fi

if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx "$target"; then
    rustup target add "$target"
fi
cargo build --release --target "$target" --package keyboard-android

libraries=android/app/src/main/jniLibs/arm64-v8a
mkdir -p "$libraries"
cp "${CARGO_TARGET_DIR:-target}/$target/release/libreliboard.so" "$libraries/"
