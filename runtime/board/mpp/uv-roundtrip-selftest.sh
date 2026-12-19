#!/bin/bash
# ⭐⭐ camh264 的**色度往返自检**（[D-059]）—— 在**板上**跑（`sh cache/_scratch/brun.sh board/mpp/uv-roundtrip-selftest.sh`）
#
# ── 它判什么（一句话）──────────────────────────────────────────
#   喂一张**已知色度**的合成帧过一遍 `camh264`，再解回来对一眼 ⇒ 答案只有两种：
#     · 对得上（40→216 还是 40→216）⇒ 编码这一路是干净的 ✓
#     · 对不上（🧪 2026-12-19 实测是 `fed(2x mod 640)` —— **横着压掉一半** ✗）⇒ 色度被降采样了 ✗
#
# ── 为什么要它（这一路已经栽过两次"看着对、其实错"）──────────────
#   🧪 用户报"可以看了，但是没有颜色" ⇒ 查下去是**两件事**：
#     ① 没做白平衡（U 均值 117.7 / V 124.7 ≠ 128）⇒ 已用灰世界修掉（`camh264 --sat/--no-wb` ✓）
#     ② ⛔ **编码这一路把色度横着压掉一半** ⇒ 画面"发闷、发灰" —— **就是这一条判出来的** ✓
#   ⚠️ 而"看着像灰度"这种症状，靠眼睛/靠猜都定不了位 ⇒ 必须有一张**已知输入**的对照 ✓
#
# ⚠️ 它需要 MPP 那个 .so（= 只能在板上跑 ✓）；比对那半在宿主机上：
#      sh board/mpp/uv-roundtrip-measure.sh
set -u
D=/tmp/uvg
rm -rf "$D"; mkdir -p "$D"
W=640; H=368; N=6

python3 - "$D/in.nv12" "$W" "$H" "$N" <<'PY'
import sys
p, w, h, n = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
y = bytes([128]) * (w * h)
uv = bytearray()
for r in range(h // 2):                      # 每行都一样 ⇒ ⛔ 纵向的错位在这一版里看不出来
    for c in range(w // 2):                  # 横向：U 40→216 · V 216→40（一条斜线 ✓ 位移/压缩都看得出来）
        uv += bytes([40 + (216 - 40) * c // (w // 2 - 1),
                     216 - (216 - 40) * c // (w // 2 - 1)])
open(p, "wb").write((y + bytes(uv)) * n)
print("  喂进去：Y=128 · U 40→216 · V 216→40（横向渐变 ×%d 帧）" % n)
PY

rm -rf "$D/out"; mkdir -p "$D/out"
# ⚠️ 白平衡**关掉**（--no-wb）：这一轮只问"编码器自己动了什么色度" ✓
camh264 "$W" "$H" 30 1500000 --out-dir "$D/out" --keep 50 --no-wb < "$D/in.nv12" > "$D/stdout" 2> "$D/log"
head -1 "$D/log" | sed 's/^/  /'
echo "  ⇒ 现在到宿主机上跑：sh board/mpp/uv-roundtrip-measure.sh"
