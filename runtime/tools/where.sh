#!/bin/sh
# where.sh —— ⭐ **"现在的事实"一屏**：该烧哪张卡 · 板上跑的是哪张 · 主机密钥指纹 · 机器名 · 叠加目录
#
# 用法：  sh tools/where.sh          （也挂在 `make check` 末尾当【提示】✓）
#
# ── 为什么要有它（[D-052] 第 2 项 · 🧪 2026-12-16 量出来的）─────────────
#   🧪 量过：**该烧哪张卡**（commit + sha256）· **主机密钥指纹** · **机器名** 这些**能推出来的事实**
#      在 `cmemory/` 里被**手抄到 2–4 处** ✗ ⇒ ⭐ **每一处都可能单独过期** ✗
#   ⇒ 这里**从磁盘事实现推**，读点（`11` / `16`）**只留指针** ⇒ **那个洞关掉** ✓
#
# ⚠️⚠️ 它**不是判据**（[D-052] 定的"提示 vs 判据"）：
#   · ⛔ **没有退出码**（永远不会把 `make check` 染红 ✓）
#   · ⭐ **读磁盘上的事实**（⇒ 不会烂 ✓）
#   · ⚠️ **问不到的就如实说"问不到"** —— ⛔ 不编、也不报错 ✓（例：板子不通 ⇒ 那一行说"问不到" ✓）
set -u
HERE="$(cd "$(dirname "$0")/.." && pwd)"
cd "$HERE" || exit 0
IP=""; U="k"
[ -f cache/provision.env ] && { . ./cache/provision.env 2>/dev/null || true; IP="${STATIC_IP:-}"; U="${USER_NAME:-k}"; }
IP="${BOARD:-$IP}"     # ⭐ 可用 `BOARD=<ip>` 临时换一台（同 Makefile 那套口径 ✓；也方便量"问不到"那条路径 ✓）

echo "── 该烧哪张卡（从 cache/ 现读）──"
IMG="$(ls -t cache/radxa-zero3w-provisioned-*.img 2>/dev/null | grep -v dirty | head -1)"
if [ -n "$IMG" ]; then
    printf '   ✅ %s\n' "$(basename "$IMG")"
    [ -f "$IMG.sha256" ] && printf '      sha256：%s…\n' "$(cut -c1-8 < "$IMG.sha256")"
else
    printf '   ⚠️ cache/ 里没有不带 -dirty 的 provisioned 镜像 ⇒ 先 make image\n'
fi
DIRTY="$(ls -t cache/*dirty*.img 2>/dev/null | head -1)"
[ -n "$DIRTY" ] && printf '   ⚠️ 另外还躺着：%s（⛔ 不可复现 ⇒ 别烧，见 13-烧录前检查表）\n' "$(basename "$DIRTY")"

echo "── 板上跑的是哪张（ssh 现读；⛔ 问不到就如实说）──"
# ⚠️⚠️ `--fast` = **不联网**：🧪 2026-12-16 量到 **这台板一次 ssh 要 4–6 秒**（ping 只 6 ms ⇒ 卡在握手 ✗）
#    ⇒ `make check` 里用快版（否则开工自检从 3 秒变 8 秒 ✗）；要那行事实就 `make where`（联网版 ✓）
if [ "${FAST:-}" = 1 ]; then
    printf '   （快版：不 ssh —— 要看板上跑的是哪张就 `make where` ✓）\n'
elif [ -z "$IP" ]; then
    printf '   ⚠️ 不知道板子地址（cache/provision.env 里没有 STATIC_IP）⇒ 问不到\n'
elif ping -c 1 -W 1 "$IP" >/dev/null 2>&1; then
    # ⚠️⚠️ **别把兜底挂在管道上**：管道的退出码**只反映最后一段** ⇒ ssh 挂了、`sed` 成功 ⇒
    #    兜底那句**永远不会触发**，而那一段就**静默空白** ✗（🧪 2026-12-16 第一版就是这么栽的
    #    —— 🔁 同一个坑我们 `16-待你验证` 里记过（`awk … | tee` 把 /etc/hosts 弄空那次）✓）
    # ⚠️⛔ 这里**一个 ssh 选项都别加花样**：🧪 2026-12-16 我加过 `-o UseDNS=no` ⇒
    #    它在**客户端**根本不是一个合法选项（`Bad configuration option: usedns` ✗）⇒
    #    每次 ssh **直接失败**、而失败被 `2>/dev/null` 吞掉 ⇒ 那一段**永远空白** ✗✗
    # ⚠️⚠️ **两个文件量的不是一回事**（🧪 2026-12-17 对面撞出来的）：
    #   · `release`      = **出卡时**写的（`BUILD_ID` 就是"烧的是哪张镜像" ✓ 这个**永远对** ✓）
    #   · `scenario`     = **出包时**写的（`scenario=` 才是"**现在生效**的是哪个场景" ✓ OTA 会更新它 ✓）
    #   ⇒ ⛔ 原来是只读 release 的 `SCENARIO` ⇒ **换过场景之后就撒谎了** ✗（同 release 那个一样：**手抄 vs 现读** ✓）
    #   ⭐ 所以**两份都报、带键名**（自解释 ✓），而且**两者不一致就当场喊** ✓
    OUT="$(ssh -o BatchMode=yes -o ConnectTimeout=5 "$U@$IP" \
            'grep -E "^(BUILD_ID|NAME|SCENARIO|VERSION)=" /etc/radxa-platform-release; echo --MARK--; grep -E "^(scenario|commit|dirty|desc)=" /etc/radxa-platform/scenario' 2>/dev/null | tr -d '"')"
    if [ -n "$OUT" ]; then
        IMG_PART="${OUT%%--MARK--*}"; SCN_PART="${OUT#*--MARK--}"
        printf '   镜像那份（出卡时写的，⛔ OTA 不碰）：\n'
        printf '%s\n' "$IMG_PART" | grep . | sed 's/^/      /'
        printf '   现在生效的场景（出包时写的，✅ OTA 会更新）：\n'
        printf '%s\n' "$SCN_PART" | grep . | sed 's/^/      /'
        # ⭐ 两个场景名不一致 ⇒ **说出来**（那意味着 OTA 换过场景，release 那份已经过期 ✓）
        R_SCN="$(printf '%s\n' "$IMG_PART" | sed -n 's/^SCENARIO=/ /;s/^ //p')"
        S_SCN="$(printf '%s\n' "$SCN_PART" | sed -n 's/^scenario=/ /;s/^ //p')"
        if [ -n "$R_SCN" ] && [ -n "$S_SCN" ] && [ "$R_SCN" != "$S_SCN" ]; then
            printf '   ⚠️ 两个场景名不一样：release 说「%s」（出卡时的）· 生效的是「%s」（OTA 后的）\n' "$R_SCN" "$S_SCN"
            printf '      ⇒ ⭐ 以【生效的那个】为准；release 那份是**历史**，⛔ 不是现状 ✓\n'
        fi
    else
        printf '   ⚠️ ssh 没回东西（主机密钥变了？跑 sh tools/board-key.sh %s ✓）\n' "$IP"
    fi
else
    printf '   ⚠️ 问不到：%s ping 不通（那台板链路一直是间歇的 ✓）\n' "$IP"
fi

echo "── 主机密钥（从 cache/board-ssh/ 现读）──"
PUB="cache/board-ssh/ssh_host_ed25519_key.pub"
if [ -f "$PUB" ]; then
    printf '   %s\n' "$(ssh-keygen -lf "$PUB" 2>/dev/null | awk '{print $2}')"
else
    printf '   ⚠️ 还没生成（第一次跑 sh tools/board-key.sh <板子IP> 时才生成 ✓）\n'
fi

echo "── 机器名 + 叠加目录（从 board/machine.conf 现读）──"
printf '   %s\n' "$(sh tools/machine-get.sh machine.name 2>/dev/null)"
D="$(sh tools/machine-get.sh --where 2>/dev/null | sed -n 's/^overlay= //p')"
case "$D" in
    *不在*) : ;;                                   # 默认空目录 ⇒ 不必占一行
    *) printf '   ⚠️ 有叠加在用：%s（⭐ 消费者那份在生效 ⇒ 卡上的值可能不来自本仓库 ✓）\n' "$D" ;;
esac
echo "   （⭐ 上面这些是**提示**，⛔ 不是判据 —— 要判定就各自去跑那条判据 ✓）"
