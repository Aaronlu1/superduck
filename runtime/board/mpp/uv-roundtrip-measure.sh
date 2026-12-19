#!/bin/bash
# ⭐ camh264 **色度往返自检**的宿主机那一半（[D-059] · 配对的是 board/mpp/uv-roundtrip-selftest.sh）
#   把板上跑出来的包拉回来、解出来，逐个采样点和"喂进去的"并排比 ⇒ 一眼看出是位移还是压缩 ✓
#
#   判据（🧪 2026-12-19 的实测）：
#     · 对得上 ⇒ 编码干净 ✓
#     · 出现 `fed(2x mod 640)` 那种"半程就对折" ⇒ ⛔ 色度被横着降了一次采样 ✗（当时就是这个）
set -u
cd "$(dirname "$0")/../.." || exit 2
# shellcheck disable=SC1091
. ./cache/provision.env
IP="${STATIC_IP:?}"; U="${USER_NAME:-k}"
D=cache/_scratch/uvg
rm -rf "$D"; mkdir -p "$D"
scp -q -o BatchMode=yes "$U@$IP:/tmp/uvg.tgz" "$D/uvg.tgz" || { echo "⚠️ 板上没跑过自检？（先跑 board/mpp/uv-roundtrip-selftest.sh）" >&2; exit 2; }
tar -xzf "$D/uvg.tgz" -C "$D"
FF=/mnt/d/04_Project/05_company/01_Tool/14_ffmpeg/ffmpeg/bin/ffmpeg.exe

python3 - "$D/uvg/out" "$D/one.h264" <<'PY'
import glob, os, sys
fs = sorted(glob.glob(os.path.join(sys.argv[1], "*.nal")), key=lambda p: int(os.path.basename(p)[:6]))
open(sys.argv[2], "wb").write(b"".join(open(p, "rb").read().split(b"\n", 1)[1] for p in fs))
print("  拼了 %d 个包" % len(fs))
PY

"$FF" -v error -f h264 -i "$D/one.h264" -frames:v 5 -pix_fmt yuv420p -f rawvideo -y "$D/a.yuv" 2>/dev/null
python3 - "$D/a.yuv" <<'PY'
import sys
w, h = 640, 368
fb = w * h * 3 // 2
raw = open(sys.argv[1], "rb").read()
cnt = len(raw) // fb
k = min(3, cnt - 1)
fr = raw[k*fb:(k+1)*fb]
uv = fr[w*h:]
print("  解回来 %d 帧 · 第 %d 帧沿横向采 8 个点：" % (cnt, k + 1))
print("     x      喂进去(U,V)     解回来(U,V)     对得上吗")
ok = 0
for i in range(8):
    c = i * (w // 2 - 1) // 7
    fu = 40 + (216 - 40) * c // (w // 2 - 1)
    fv = 216 - (216 - 40) * c // (w // 2 - 1)
    gu, gv = uv[2*c], uv[2*c + 1]
    good = abs(gu - fu) <= 12 and abs(gv - fv) <= 12
    ok += 1 if good else 0
    print("     %3d    (%3d, %3d)     (%3d, %3d)     %s" % (c*2, fu, fv, gu, gv, "✓" if good else "✗"))
print("  ⇒ 8 个点里对上 %d 个 %s" % (ok, "（色度这一路是干净的 ✓）" if ok >= 7 else "（⛔ 色度被动过 —— 见 [D-059]）"))
PY
