#!/bin/sh
# ⭐⭐ 在【宿主机】上验：面板【卡内两段】在**真浏览器**里各刷各的（[D-063] / [D-060] 第 2 步）
#
# 为什么要这一条：单测钉的是**服务端那半边**（DOM 形状 / 段里装哪些行 / 秒数挂在 section 上 ✓）。
#   ⚠️ 而"两个计时器真的各按各的走"只在**浏览器里**才算数 ——
#   上一轮那个 `loc` 没定义的真 bug 就**只活在这一半**（单测全绿、页面上卡根本刷不动 ✗）。
#
# 做法（⛔ 不碰板子 · ⛔ 不打印令牌）：
#   ① 宿主机上起一个 local webd（临时凭据，用完就删）
#   ② 前面挂一个【记账代理】⇒ 每个请求的路径落一个文件
#   ③ Windows 侧的 Chrome 无头跑 `/debug?g=hat` 15 秒**虚拟时间** ⇒ 读回 DOM + 数请求
#
# 判据（都在下面打印 ✅/❌）：
#   · 真拆的卡：`/api/card/<键>` 的次数 **≥ 5 倍**于 `?part=chk`（1 s vs 5 s ✓）
#   · **没拆的卡：一次 `?part=chk` 都不该有**（DOM 上没那一段 ⇒ JS 压根不请求 ✓）
#   · DOM 里：真区域只有那三张卡上才有 · 标题写着"每 5 秒" ✓
#     （⚠️ 数"真区域"要用**整个开标签** —— 光数 `data-region="chk"` 会把 **JS 源码里那个
#      选择器字面量** 也数进去 ⇒ "0 个真区域"也会数出 1 ✗ 我第一版就栽在这儿）
#
# ⚠️ 为什么它在 `tools/` 而不是 `_scratch/`：这条是"**这一轮真栽过的那种 bug**"的复现手段
#    （🧪 红半边当场量到过：把 `location.search` 改回 `loc.search` ⇒ `/api/card/*` **一次都没有**，
#      而 DOM 结构看着**完全正常** ⇒ 正是"看着对、其实没在工作" ✓）⇒ 照本仓规矩，
#      复现脚本**进仓库**（⛔ 别丢在 `_scratch` 里，清了就没人复现得了 ✓）
# 跑法：`sh tools/verify-two-regions.sh`（宿主机上手工跑；⚠️ 要 sudo 写 /etc/webd.auth + Windows 侧有 Chrome）
set -u
cd /home/k/radxa_platform || exit 2
# shellcheck disable=SC1091
. ./env.sh >/dev/null 2>&1 || { echo "env.sh 加载不了 ⇒ 停"; exit 3; }   # ⭐ cargo 在它后面才上 PATH
AUTH=/etc/webd.auth
DIR=/tmp/panel-two
PORT=8090
LOG=$DIR/proxy.log
CH="/mnt/c/Program Files/Google/Chrome/Application/chrome.exe"
[ -x "$CH" ] || CH="/mnt/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"

echo "── 0. 临时凭据（⛔ 只落在**宿主机**上，板子一个字不动；用完必删）──"
printf 'localtest:throwaway\n' | sudo -n tee "$AUTH" >/dev/null || { echo "写不了 $AUTH ⇒ 停"; exit 3; }
cleanup() {
    [ -n "${PX:-}" ] && kill "$PX" 2>/dev/null
    [ -n "${WD:-}" ] && kill "$WD" 2>/dev/null
    sudo -n rm -f "$AUTH"                       # ⭐ 凭据一定要删（哪怕中途出错 ✓）
    [ -n "${KEEP:-}" ] || rm -rf "$DIR"
}
trap cleanup EXIT INT TERM

echo "── 1. 起 webd（宿主机 · 这一步和板子上那份是同一支二进制）──"
cargo build -p webd >/dev/null 2>&1 || { echo "编不过 ⇒ 停"; exit 4; }
rm -rf "$DIR"; mkdir -p "$DIR"
./target/debug/webd >"$DIR/webd.log" 2>&1 & WD=$!
sleep 1
printf '  /health → %s\n' "$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:8080/health)"

TOK=$(printf 'localtest:throwaway' | base64 -w0)   # ⭐ 令牌只在这儿拼，⛔ 不打印

echo "── 2. 挂记账代理（127.0.0.1:$PORT → 8080）──"
python3 tools/page-proxy-log.py "$LOG" "$PORT" >"$DIR/proxy.err" 2>&1 & PX=$!
sleep 1
printf '  代理 /health → %s\n' "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT/health")"

echo "── 3. 无头 Chrome 跑两页（各 15 秒虚拟时间）──"
# ⭐ 两页：HAT 组（声卡/摄像头/头 IMU/ToF）+ Bus 组（舵机总线**契约来源** + 机身 IMU ✓）
#    ⚠️ 一页看不全：调试页一次只渲一组（[D-030]）⇒ 想看哪一组就得开哪一组 ✓
#
# ⛔⛔ **"整块那一档"（总览 `/` · 日志 `/log`）在这里量不了** —— 那两页会把无头 Chrome 的
#    **虚拟时间冻住**：🧪 量到只来 **1 笔** `/api/work` 就没下文了、Chrome 一直跑到被 timeout 杀掉、
#    **dump 是 0 字节**；而且**把那一档的闸摘掉再跑也一样冻** ⇒ 那是**工装的边界**，⛔ 不是那道闸的事 ✓
#    （`/log` 那页更明显：宿主机上它每次都要调 `journalctl`，那次调用会卡住 ✓）
#    ⇒ 那一档的节拍（[D-063] 顺手补的那道闸）**只能在代码上判**（HEAD 的 `tick` 那段确实没有任何
#      节拍判断 ✓）—— ⛔ **别在这儿摆一个"✅"**：那会把"没量"说成"量过" ✗
#    （🔁 同上一轮记的那个坑：**页面里挂着没完成的请求 ⇒ 虚拟时间不往前走** ✓）
# ⚠️ 每页**各一个 profile 目录**（同一个目录连续用会被上一只 Chrome 锁住 ⇒ dump 出 0 字节 ✗
#    🧪 栽过一次：三页共用 `$DIR/prof` ⇒ 前两页 dump 是 0 ✓）
for page in "debug?g=hat|hat" "debug?g=bus|bus"; do
    p=${page%%|*}
    name=${page##*|}
    timeout 120 "$CH" --headless=new --disable-gpu --no-first-run --user-data-dir="$DIR/prof-$name" \
        --virtual-time-budget=15000 --dump-dom "http://localhost:$PORT/$p&token=$TOK" \
        >"$DIR/dom-$name.html" 2>"$DIR/chrome-$name.err"
    printf '  %-12s dump %s 字节\n' "$p" "$(stat -c %s "$DIR/dom-$name.html")"
done

echo "── 4. 账：每个路径各来了几次（token 已抹掉）──"
sort "$LOG" | uniq -c | sort -rn | head -20

# ⚠️ 页面里那个子菜单选中的组会**跟着 URL 一起传下去**（`?g=hat` ✓）⇒ 卡的请求也带着它
#    ⇒ 判"现在 / 判断"两笔账时按 **part=chk 在不在** 分，⛔ 别按整条 URL 相等去分 ✓
now_n() { grep "^/api/card/$1" "$LOG" 2>/dev/null | grep -vc 'part=chk' || true; }
chk_n() { grep "^/api/card/$1" "$LOG" 2>/dev/null | grep -c 'part=chk' || true; }
pair() {   # pair <卡> <最少倍数>
    n=$(now_n "$1"); c=$(chk_n "$1")
    if [ "$c" -ge 1 ] && [ "$n" -ge $(( $2 * c )) ]; then
        echo "  ✅ $1：【现在】$n 次 · 【判断】$c 次（≥$2 倍 ✓ 两段各刷各的）"
    else
        echo "  ❌ $1：【现在】$n 次 · 【判断】$c 次（该 ≥$2 倍 —— 两段没分开？）"
    fi
}
none() {   # none <卡>：**不该**有判断那一段
    c=$(chk_n "$1")
    if [ "$c" -eq 0 ]; then
        echo "  ✅ $1：一次 part=chk 都没有 ✓（它没那一段 —— 不装样子 ✓）"
    else
        echo "  ❌ $1：有 $c 次 part=chk（它 DOM 上不该有那一段 ✗）"
    fi
}

echo "── 5. 判据（真浏览器 · ⭐ 这组数是「卡刷得动」的正面证据）──"
pair audio 5      # 实时 1 s vs 判断 5 s
pair head-imu 5
pair camera 2     # ~2 s vs 判断 5 s
none tof          # 三行全是读数 ⇒ 没那一段（同一页上的**反例** ✓）
none servo        # ⭐ 契约来源（[D-063] 选的"甲"）：它的行**全算现在** ⇒ 没那一段 ✓
none body-imu     # 六行全是读数 ⇒ 没那一段 ✓
pair servo 5      # ⚠️ servo 是"没那一段"的卡，pair 会 ❌ —— 只用来**看它刷得动**（次数 >0 ✓）
echo "  ⚠️ 上面那个 pair servo 的 ❌ 是**故意留着看的**（它本来就不该有判断段 ✓）"
# ⛔ **"整块那一档"的节拍**（`/api/work`）—— **这条测不了**（上面那段注释写了为什么：那页冻虚拟时间）
#   ⇒ 如实写在这儿，⛔ 别摆 ✅（"没量"不许说成"量过" ✓）
echo "  ⛔ /api/work（整块那一档，[D-063] 补的那道闸）：**没量**（那两页会把虚拟时间冻住 ✗）—— 只按代码判 ✓"

echo "── 6. DOM：两段 / 两个节拍 / 那句标题 ──"
# ⚠️⚠️ 数"真区域"要用**整个开标签**（`<div class="chk" data-region="chk">`）——
#   🧪 我第一版拿 `data-region="chk"` 去数，多出一个 —— 那是 **JS 源码里那句
#      `[data-region="chk"]`**（选择器字面量）被数进来了 ✗（0 处真区域也能数出 1 ✓）
for g in hat bus; do
    f="$DIR/dom-$g.html"
    printf '  g=%-4s 真区域：现在 %s 个 · 判断 %s 个\n' "$g" \
        "$(grep -o '<div data-region="now">' "$f" | wc -l)" \
        "$(grep -o '<div class="chk" data-region="chk">' "$f" | wc -l)"
    printf '         data-cad：%s · data-chk：%s\n' \
        "$(grep -o 'data-cad="[0-9]*"' "$f" | sort | uniq -c | tr '\n' ' ')" \
        "$(grep -o 'data-chk="[0-9]*"' "$f" | sort | uniq -c | tr '\n' ' ')"
    printf '         标题：%s\n' "$(grep -o '判断 · 账 · 每 [0-9]* 秒' "$f" | sort | uniq -c | tr '\n' ' ')"
done
# ⭐ 活区那条规矩在**真 DOM**里再核一次：一张卡里 iframe 必须在 live 段里、**在它自己的【现在】段之前** ✓
#   ⚠️ 得**只看那一张卡**（同一页上别的卡也有【现在】段 ⇒ 拿全文第一个位置去比会错 ✗）
awk 'BEGIN{RS="</section>"} /data-key="camera"/ {print; exit}' "$DIR/dom-hat.html" > "$DIR/cam-sec.html"
f="$DIR/cam-sec.html"
IL=$(grep -bo 'data-live="1"' "$f" | head -1 | cut -d: -f1)
IF=$(grep -bo '<iframe' "$f" | head -1 | cut -d: -f1)
IN=$(grep -bo '<div data-region="now">' "$f" | head -1 | cut -d: -f1)
if [ -n "$IL" ] && [ -n "$IF" ] && [ -n "$IN" ] && [ "$IL" -lt "$IF" ] && [ "$IF" -lt "$IN" ]; then
    echo "  ✅ 活区（iframe）住在 live 段里，而且在【现在】段之前 ✓（替换它不碰流 ✓）"
else
    echo "  ❌ iframe 的位置不对（live=$IL iframe=$IF now=$IN）"
fi
echo "  （chrome.err 末行：$(tail -1 "$DIR/chrome-hat.err" | cut -c1-90)）"
