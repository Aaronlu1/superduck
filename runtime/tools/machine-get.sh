#!/bin/sh
# machine-get.sh —— ⭐ **读"这台机器的事实"的唯一入口**（带【叠加】）· [D-051]
#
# 用法：
#   sh tools/machine-get.sh <键>          # 打印那一条的**最终值**（键值行；后读的赢）
#   sh tools/machine-get.sh --cat         # 打印**生效后的整份**（键值行 + 服务行；注释/空行去掉）
#   sh tools/machine-get.sh --raw-files   # 打印它读了哪些文件（底层 + 各叠加）—— 给"要扫原文"的判据用
#   sh tools/machine-get.sh --where       # 打印叠加目录的最终来源（诊断用）
#
# ── 为什么有"叠加"这一层（[D-050] ③ · [D-051]）──────────────────────
#   ⚠️ 消费者的机器事实（`machine.name` · "这台机器现在装了哪几台舵机"之类）
#      **⛔ 不能落在 `runtime/` 里面** —— 否则"`runtime/` 是逐字快照"（R 判据 = 差 0）
#      每次重移植都要重改一遍 ✗
#   ⭐ 形状照 systemd 的 drop-in：**按文件名字典序叠加，后读的赢** ✓
#
# ── 叠加目录从哪来（按顺序找，第一个非空的赢）────────────────────
#     ① 环境变量 `MACHINE_D`（⚠️ 直调脚本时能用；**经 `make image` 传不进来**——sudo 会清环境 ✗）
#     ② 指针文件 `cache/machine.d.path`（里面写一行路径）—— ⭐ **穿 sudo 没问题** ✓
#     ③ 默认 `board/machine.d/`（⭐ 本仓库里**通常是空的** ⇒ 行为**一字不变** ✓）
#   ⛔ 读不到就当没有 —— **不报错** ✓
#
# ── 两种"后读的赢"（⛔ 别混）────────────────────────────────────
#   · **键值行**（`machine.name = …`）⇒ 按**键**覆盖 ✓
#   · **服务行**（`robotd|unit|脚本|用户:组|环境变量|说明`）⇒ 按**服务名**整行覆盖 ✓
#     ⭐ 这一条就是把"**服务行的环境变量列**"那条通道补上的地方（🧪 对面 12-16 量出来的缺口 ✓）
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
BASE="$HERE/board/machine.conf"

overlay_dir() {
    if [ -n "${MACHINE_D:-}" ]; then printf '%s\n' "$MACHINE_D"; return; fi
    if [ -f "$HERE/cache/machine.d.path" ]; then
        head -1 "$HERE/cache/machine.d.path"
        return
    fi
    printf '%s\n' "$HERE/board/machine.d"
}

raw_files() {
    printf '%s\n' "$BASE"
    d="$(overlay_dir)"
    for f in "$d"/*.conf; do
        [ -f "$f" ] || continue            # ⚠️ 目录不在时 glob 不展开 ⇒ 这一句兜住 ✓
        printf '%s\n' "$f"
    done
}

# 生效后的整份（键值行 + 服务行 · 后读的赢 · 去掉注释与空行）
effective() {
    # shellcheck disable=SC2046
    awk '
        /^[[:space:]]*#/ { next }
        /^[[:space:]]*$/ { next }
        {
            k = ""
            if (index($0, "|") > 0) {
                split($0, a, "|"); k = "ROW:" a[1]
            } else if ($0 ~ /^[A-Za-z_][A-Za-z0-9_.-]*[[:space:]]*=/) {
                # ⚠️⚠️ 键的字母表里**必须有 `-`** —— 我们的键有 `kernel.module.head-imu` 这种 ✗
                #    （🧪 2026-12-16 第一版漏了它 ⇒ 那几行被静默跳过 ⇒ `mach_get` 返回空
                #     ⇒ 场景包直接打不出来 ✓；⚠️ 而 `make check` **抓不到**（它不打包场景）✗）
                split($0, b, "="); k = "KEY:" b[1]
            } else { next }
            gsub(/[[:space:]]/, "", k)
            if (!(k in order_n)) { order_n[k] = ++n; keys[n] = k }
            val[k] = $0
        }
        END { for (i = 1; i <= n; i++) if (keys[i] in val) print val[keys[i]] }
    ' $(raw_files)
}

case "${1:-}" in
    --cat)        effective ;;
    --raw-files)  raw_files ;;
    --where)      printf 'base   = %s\n' "$BASE"; printf 'overlay= %s（%s）\n' "$(overlay_dir)" \
                      "$([ -d "$(overlay_dir)" ] && echo 在 || echo '不在（⇒ 就当没有 ✓）')" ;;
    -h|--help|"")
        sed -n '2,30p' "$0" | sed 's/^# /  /; s/^#$/  /'
        exit 0 ;;
    *)
        # ⭐ 只取键值行 —— 用**转义过的**键去匹配（`log.storage` 里那个 `.` 是字面的，⛔ 不是正则 ✓）
        k="$(printf '%s' "$1" | sed 's/\./\\./g')"
        effective | sed -n "s/^$k *= *//p" | head -1
        ;;
esac
