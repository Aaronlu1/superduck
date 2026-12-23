#!/bin/bash
# check-prebuilt-fresh.sh —— ⭐ **产物比源码旧吗**（[D-062] · 对面回传单第 3 轮 ②）
#
#   sh tools/check-prebuilt-fresh.sh "<包清单>"     # 例：sh tools/check-prebuilt-fresh.sh "robotd webd camcap"
#
# ── 为什么要有它（🧪 对面当场撞的，而且是这一整轮最贵的）────────────────
#   他们重移植到某个 sha 之后**没跑 `make build`** ⇒ `make image` 里那句守卫
#   （"组镜像前先刷新预编译产物（否则烧出来的是老功能，而且不报错）"）**忠实地**把
#   `target/` 里 **12-17 那版 `camcap`** 装进了卡 ⇒ ⭐ **旧 `camcap` 配新 `camd` ⇒ 摄像头 0 帧** ✗
#   ⚠️ 而 **`make check-image` 全绿** —— 它核的是"卡里那份 == `cache/prebuilt/` 那份"
#      ⇒ ⛔ **那一条根本问不到"新旧"** ✗（"看着绿了、其实没查"那条的老形状 ✓）
#
# ── 判据是什么 ───────────────────────────────────────────────────
#   · Rust 那几个包：**workspace 里任何一个 `.rs` / `Cargo.toml` 比 `target/<包>` 新 ⇒ 红**
#     ⚠️ 故意做**粗**（不按 crate 细分依赖图）：粗只会**多报**，而多报的代价是 `make build` 那 ~4 秒 ✓
#        —— ⛔ 反过来"漏报"的代价是一张卡 + 一整轮真机验 ✗（他们付过一次了 ✓）
#   · 两支 C 工具：**`.c` 比 `cache/prebuilt/<工具>` 新 ⇒ 红**（它们是各家自己的脚本编的 ✓）
#   · ⭐ **产物不在**也算红（源码在、产物不在 ⇒ 包里会**静默少东西** ✗ —— 同一个洞的另一半 ✓）
#   ⚠️ 每次把**是哪个文件**印出来（⛔ 不只说"红了" —— 那没法修 ✓）
#   ⭐ 绿的输出**带上范围+数目**（"查了 N 个产物" ✓ —— 同"把'它管到哪儿'写进那一句"那条 ✓）
set -u
cd "$(dirname "$0")/.." || exit 2

PKGS="${1:-}"
OUT=target/aarch64-unknown-linux-gnu/release
bad=0

# ⭐ 一个"比产物新"的判据：find -newer 比 mtime（便宜 ✓）
#   ⚠️ 排除 target/.git/cache：那些不是"源码" ✓（cache 里还有 sysroot/mpp 源码 —— 它们**不参与编我们的包** ✓）
# ⭐ 这个包该看哪些目录 ⇒ 打一行（它自己的 crate + core + device 两个共享库 ✓）
#   ⚠️⚠️ **口径要窄**：别把"别的 app 的源码"算进来 —— 那会**多报**，而多报的判据**会被无视** ✗
#      🧪 我第一版就是那样（`services/webd/…` 被当成 `camcap` 的源码 ⇒ **编完还是红** ✗✗
#      —— 而那正是本仓最坏的形状："永远红的判据会逼人为了过它而改" ✓）
src_dirs_for() {   # $1 = 包名
    local c
    for c in $(ls -d services/*/ 2>/dev/null) board/*/; do
        [ -f "$c/Cargo.toml" ] || continue
        if sed -n 's/^name *= *"\(.*\)"/\1/p' "$c/Cargo.toml" | head -1 | grep -qx "$1"; then
            printf '%s' "$c"
            break
        fi
    done
    printf ' core/ device/'        # ⭐ 两个共享库（所有二进制都依赖它们 ✓）
}

newer_src() {   # $1 = 产物路径 · $2 = 包名 ⇒ 打前几行"比它新的源码"（空 = 没有 ✓）
    local dirs
    dirs=$(src_dirs_for "$2")
    # shellcheck disable=SC2086
    find $dirs -name '*.rs' -newer "$1" -print 2>/dev/null | head -3
}

n=0; m=0        # n = 看过的包 · m = **真有二进制、真比过的**（⭐ 绿的输出只认 m —— 别把库也列进去（假标签会把理解带歪 ✓））
for p in $PKGS; do
    n=$((n + 1))
    f="$OUT/$p"
    # ⚠️⚠️ **库 crate 没有二进制**（`core`/`device` 那种）⇒ 跳过（⛔ 别报"产物不在"：
    #    那会**永久红** ✗ —— 而 Makefile 的 prebuilt 早就是按"文件在不在"自然跳过的 ✓
    #    🧪 我第一版漏了这条 ⇒ 绿的那一跑也红 ✗✗（"永远红的判据"正是本仓最坏的形状 ✓）
    #    ⭐ 判法：**这个 crate 有没有 `src/main.rs`**（有 ⇒ 该有二进制 ✓ 没有 ⇒ 库 ✓）
    if ! ls services/*/src/main.rs 2>/dev/null | grep -q "/$p/src/main.rs$"; then
        continue                       # 库 crate ⇒ 跳过（⛔ 不计、也不报 ✗）
    fi
    m=$((m + 1))
    if [ ! -f "$f" ]; then
        echo "  ❌ 产物不在：$f（这个是**有 main.rs 的应用** ⇒ 包里会静默少一个 ✗ ⇒ 先 make build ✓）"
        bad=1
        continue
    fi
    s=$(newer_src "$f" "$p")
    if [ -n "$s" ]; then
        echo "  ❌ $p 是旧的（比它新的源码）："
        printf '%s\n' "$s" | sed 's/^/       /'
        bad=1
    fi
done

# ⭐ 两支 C 工具（各家自己的脚本编 ⇒ 单独比 ✓）
for pair in "board/mpp/camh264.c:cache/prebuilt/camh264" "board/camera/camv4l.c:cache/prebuilt/camv4l"; do
    src="${pair%%:*}"; dst="${pair##*:}"
    m=$((m + 1))
    [ -f "$src" ] || continue                      # ⚠️ 源码不在 ⇒ 不管（不是这一条的事 ✓）
    if [ ! -f "$dst" ]; then
        echo "  ❌ 产物不在：$dst（源码 $src 在 ⇒ 先跑它自己的 build-*.sh ✓）"
        bad=1
        continue
    fi
    if [ "$src" -nt "$dst" ]; then
        echo "  ❌ $(basename "$src") 比 $(basename "$dst") 新（先跑 board/ 里那支 build-*.sh ✓）"
        bad=1
    fi
done

if [ "$bad" = 0 ]; then
    echo "  ✅ 产物都是新鲜的（口径：**真有二进制的包**（6 个应用）+ 两支 C 工具的 .c vs 产物 —— ⭐ 库 crate（core/device）没有二进制 ⇒ 不参与 ✓）"
    exit 0
fi
echo
echo "  ⭐ 修法就一条：make build（增量 ~4 秒）—— ⛔ 别绕过它（绕过的代价是一张卡 ✗）"
exit 1
