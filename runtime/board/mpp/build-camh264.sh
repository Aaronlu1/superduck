#!/bin/sh
# build-camh264.sh —— **交叉编** board/mpp/camh264.c（⛔ 不在板上编：那是 [D-048] ③ 的决定 ✓）
#
#   sh board/mpp/build-camh264.sh        # 产物 → cache/prebuilt/camh264（组镜像/场景包会取它 ✓）
#
# ── 三条纪律 ────────────────────────────────────────────────────
#   ① ⭐ 源码**不进仓库**：脚本去拉**钉住的 sha**（照本仓 kernel module 那条老路 ✓）
#      ⚠️ 只借它的 **头文件**（+ sample 当权威）⇒ ⛔ 卡上只需要那个 `.so` ✓
#   ② ⭐ **必须用真头文件**：🧪 2026-12-17 实测 `mpp_buffer_group_get_internal` 在 .so 里
#      **没有导出** —— 它是 `inc/mpp_buffer.h` 里的**宏** ⇒ 手写结构体/自己写 FFI 会**静默翻车** ✗
#   ③ ⭐ 链接的是 `cache/prebuilt/librockchip_mpp.so.0`（**我们自己在发的那个** ✓）
#      ⇒ ABI 被【真头文件 + 真 .so 的符号表】**两边钉住** ✓
#
# ⚠️ 头条下载**很慢**（github 那条路 25.6 kB/s 级别 ✗，🧪 D-047 记的）⇒ 拉过一次就留在
#    `cache/mpp-src/`（**不进版本库** ✓）⇒ 之后这条命令只在本地编 ✓
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SHA=9b56348cc61393c84662e6d6dd78feae67773a36
SRC="$ROOT/cache/mpp-src/mpp-$SHA"
TAR="$ROOT/cache/mpp-src/mpp.tar.gz"

if [ ! -d "$SRC/inc" ]; then
    echo "==> 拉 MPP 源码（钉住的 sha $SHA）"
    mkdir -p "$ROOT/cache/mpp-src"
    [ -f "$TAR" ] || curl -sSL --retry 5 --retry-delay 3 --retry-all-errors \
        -o "$TAR" "https://codeload.github.com/rockchip-linux/mpp/tar.gz/$SHA"
    tar xzf "$TAR" -C "$ROOT/cache/mpp-src"
fi
[ -d "$SRC/inc" ] || { echo "❌ 头文件还是不在（$SRC/inc）" >&2; exit 2; }

command -v zig >/dev/null 2>&1 || { echo "❌ 没有 zig（先 source env.sh）" >&2; exit 2; }
echo "==> 编 camh264（zig cc · aarch64 · glibc 2.31 —— 和 Rust 那边同一个目标 ✓）"
# shellcheck disable=SC2086
zig cc -target aarch64-linux-gnu.2.31 -O2 -Wall -Wextra \
    -I"$SRC/inc" \
    -o "$ROOT/cache/prebuilt/camh264" \
    "$ROOT/board/mpp/camh264.c" \
    "$ROOT/cache/prebuilt/librockchip_mpp.so.0"   # ⚠️ 直接给路径（zig 的 lld **不认 `-l:` 那种写法** ✗）
ls -la "$ROOT/cache/prebuilt/camh264"
file "$ROOT/cache/prebuilt/camh264" | sed 's/^/    /'
echo "✅ 产物：cache/prebuilt/camh264（⭐ 它只认那个 .so —— 卡上有 ✓ · 宿主机上没有 ⇒ 不能在宿主机跑 ✓）"
