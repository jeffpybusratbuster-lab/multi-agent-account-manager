#!/usr/bin/env bash
set -euo pipefail

case "${2:-}" in
  "")
    echo "缺少输出目录参数" >&2
    exit 1
    ;;
  /*)
    out_dir="$2"
    ;;
  *)
    mkdir -p "$2"
    out_dir="$(cd "$2" && pwd)"
    ;;
esac

cd "$(dirname "$0")"
export CGO_ENABLED=1
tags="with_quic,with_utls"
flags=(-mod=readonly -trimpath -buildvcs=false -ldflags="-s -w" -tags="$tags")

case "$1" in
  android)
    sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
    ndk="${NDK_HOME:-${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}}"
    if [ -z "$ndk" ]; then
      for candidate in "$sdk"/ndk/*; do
        [ ! -d "$candidate" ] || ndk="$candidate"
      done
    fi
    if [ -z "$ndk" ] || [ ! -d "$ndk/toolchains/llvm/prebuilt" ]; then
      echo "Android NDK 未找到，请设置 NDK_HOME" >&2
      exit 1
    fi
    clang_dir=""
    for candidate in "$ndk"/toolchains/llvm/prebuilt/*/bin; do
      if [ -d "$candidate" ]; then
        clang_dir="$candidate"
        break
      fi
    done
    if [ -z "$clang_dir" ]; then
      echo "Android NDK clang 未找到" >&2
      exit 1
    fi
    export GOOS=android
    export CGO_LDFLAGS="-Wl,-z,max-page-size=16384"
    for spec in 'arm64 arm64-v8a aarch64-linux-android' 'arm armeabi-v7a armv7a-linux-androideabi' 'amd64 x86_64 x86_64-linux-android' '386 x86 i686-linux-android'; do
      read -r arch abi triple <<< "$spec"
      mkdir -p "$out_dir/$abi"
      GOARCH="$arch" GOARM=7 CC="$clang_dir/${triple}24-clang" \
        go build "${flags[@]}" -buildmode=c-shared -o "$out_dir/$abi/libdiehao_sing_box.so" .
      rm "$out_dir/$abi/libdiehao_sing_box.h"
    done
    ;;
  ios)
    export GOOS=ios
    case "$3" in
      aarch64-apple-ios) export GOARCH=arm64; triple=arm64-apple-ios16.0; sdk=iphoneos ;;
      aarch64-apple-ios-sim) export GOARCH=arm64; triple=arm64-apple-ios16.0-simulator; sdk=iphonesimulator ;;
      x86_64-apple-ios) export GOARCH=amd64; triple=x86_64-apple-ios16.0-simulator; sdk=iphonesimulator ;;
      *) echo "不支持的 iOS 架构 $3" >&2; exit 1 ;;
    esac
    export CC="xcrun --sdk $sdk clang"
    export CGO_CFLAGS="-target $triple"
    export CGO_LDFLAGS="-target $triple"
    mkdir -p "$out_dir"
    go build "${flags[@]}" -buildmode=c-archive -o "$out_dir/libdiehao_sing_box.a" .
    ;;
  *) exit 1 ;;
esac
