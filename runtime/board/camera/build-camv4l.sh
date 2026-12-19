#!/bin/sh
# build-camv4l.sh —— **交叉编** board/camera/camv4l.c（⛔ 不在板上编：那是 [D-048] ③ 的决定 ✓）
#
#   sh board/camera/build-camv4l.sh        # 产物 → cache/prebuilt/camv4l（组镜像/场景包会取它 ✓）
#
# ⚠️ 和 `camh264` 那条不一样：这一支**只认 libc 和内核头**（V4L2 那套 ioctl ✓）
#    ⇒ 不用拉第三方源码、也不用链任何 .so ✓（所以它**能**在别的 Linux 上编 ✓）
# ⚠️ 目标仍然钉死 aarch64 + glibc 2.31（和 Rust 那条同一个地板 ✓）
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
command -v zig >/dev/null 2>&1 || { echo "❌ 没有 zig（先 source env.sh）" >&2; exit 2; }

echo "==> 编 camv4l（zig cc · aarch64 · glibc 2.31）"
# shellcheck disable=SC2086
zig cc -target aarch64-linux-gnu.2.31 -O2 -Wall -Wextra \
    -o "$ROOT/cache/prebuilt/camv4l" \
    "$ROOT/board/camera/camv4l.c"
ls -la "$ROOT/cache/prebuilt/camv4l"
file "$ROOT/cache/prebuilt/camv4l" | sed 's/^/    /'
echo "✅ 产物：cache/prebuilt/camv4l"
