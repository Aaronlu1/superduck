#!/bin/sh
# 文档体检：**索引 / 注释里写的文件，真的存在吗？**
#
#   sh tools/check-docs.sh
#
# ── 为什么要它 ──────────────────────────────────────────────────
#   文档之间靠**相对链接**互相指（README 的索引、CLAUDE.md 的指针、各 doc 的"见 XXX"）。
#   ⚠️ **重命名/搬目录之后，链接会静默失效** —— 点进去 404，而没有任何东西会提醒你。
#   🧪 2026-12-01 那天搬 `board/camd` → `board/camera`、`board/tlv320aic3x` → `board/audio/`，
#      全靠**手工 grep 找引用**；漏一处就没人知道。
#
# ⭐ 这条思路是从 MCU 那套记忆框架借的（`render_claude_md.py --check`）：
#    他们的判据是"**生成物和片段一致吗**"，我们没那层渲染，但有等价的一条 ——
#    "**索引和实物一致吗**"。判据都是**退出码**，不靠人眼。
#
# ⚠️ 它只管**相对路径的文件链接**：http(s) / 锚点 `#xx` / mailto 不查
#    （查外链要联网，而且会因网络时变而误报 —— 那种"判据"没人会信）。
#
# ── ⭐⭐ 扫描面与豁免（2026-12-16 · [D-050] 的第 2 轮那半）──────────────
#   · 查哪些**文件**：工作区里的 `.md` · `.sh` · `.py` · `.rs`
#   · 查哪些**行**：`.md` 全文 · `.sh`/`.py` 的 `#` 注释 · `.rs` 的 `//` 注释
#     ⭐ 理由：**注释里的链接一样会死** —— 🧪 `tools/resource-baseline.sh` 里那条
#        `../../docs/场景搭建-原则.md` 就是**写在注释里**活到 2026-12-16 的 ✗
#   · ⭐ **三类豁免**（⚠️ 每加一条就是一个**盲区** —— 如实写在下面，⛔ 不假装没代价）：
#     ⑥ **代码围栏**（` ``` ` 或 `~~~` 之间**整段跳过**）：那里是"**字面的例子**"，不该按链接要求 ✓
#     ⑦ **`code span`**（一行里反引号之间的摘掉）—— ⚠️ **盲区**：**不成对**的反引号摘不干净（会漏摘）✓
#     ⑧ **heredoc 体**（`<<EOF … EOF` 之间）：那是"**写进别的文件**的正文"，
#        不是本文件的链接（👈 这条按对面第 1 轮的建议加的，⛔ 不进 heredoc 体 ✓）
#   · ⚠️ **没扫的**：`.conf` / `.service` / `.toml` / `.json`（要扫得先想清它们的注释形态）·
#     以及所有外链 ✓（同上面那条理由）
#   · ⚠️⚠️ **还有一条盲区（2026-12-16 对面提醒的）**：**页内锚点**（`](#某标题)`）——
#     下面把 `#` **后面的部分切掉了** ⇒ **锚点本身从来没被查过** ✗
#     （🧪 对面那天就写了一个**猜的**锚点：一个"**看着是个链接、其实没人核**"的东西 ✓）
#     🧪 **我们数过（2026-12-16）**：全仓**只有 9 个**这类锚点（都在 `cmemory/10-决策日志.md`），
#     **9/9 都指得到对应的标题** ✓ ⇒ ⭐ **没有实例 ⇒ 不加判据**（照"潜伏不是活的"那条取舍 ✓）。

set -u
cd "$(git rev-parse --show-toplevel 2>/dev/null || echo "$(dirname "$0")/..")"

bad=0
HITS=/tmp/check-docs-hits

# ── ① 抽：把「文件 + 目标」一行一行抽出来（这一个 # 是 3 类豁免的落点）
#   ⚠️ 用 **python3** 而不是 grep/sed：⑥⑦⑧ 那三类豁免用 shell 写不清（会越写越绕）✓
#   ⚠️ heredoc 用**带引号**的（`<<'PY'`）⇒ 里面的引号/反引号**不会被本层 shell 展开** ✓
#     （🎯 这条正是 [01-准则](../cmemory/01-准则与工作方式.md) 引号五条里那句"层数 ≥2 就改走文件"）
#   ⭐ `--others` 不能省：光 `git ls-files` 只列**索引里的** ⇒ **未跟踪的文件对这条判据隐形** ✗
#     （🔁 「让判据看得见」和「逼人先 `git add`」不是同一件事 ✓）
python3 - > "$HITS" <<'PY'
import re, subprocess

def ls(*pats):
    cmd = ["git", "-c", "core.quotePath=false", "ls-files",
           "--cached", "--others", "--exclude-standard"] + list(pats)
    out = subprocess.run(cmd, capture_output=True, text=True).stdout
    return sorted(f for f in out.splitlines() if f)

LINK = re.compile(r"\]\(([^)]*)\)")
SKIP = ("http://", "https://", "mailto:", "ftp://")

def hits_of(body):
    body = re.sub(r'`[^`]*`', '', body)                 # ⑦ code span 摘掉
    #   ⚠️ 这里**用单引号**是必须的：双引号里套反引号会被 `tools/check-quotes.sh` 抓到 ✗
    #      （🧪 2026-12-16 我第一版就是双引号 ⇒ `make check` 当场报 2 处 ✓）
    #      ⭐ 而且这条判据自己就写着正解：**改成单引号**（Python 里一样合法 ✓）
    for m in LINK.finditer(body):
        t = m.group(1).split("#")[0].strip()
        if not t or t.startswith(SKIP):
            continue
        yield t

def scan(path):
    try:
        text = open(path, encoding="utf-8", errors="replace").read()
    except OSError:
        return
    print("__FILE__\t%s" % path)                        # ⭐ 报"扫了哪些文件"（下面好数数）
    md = path.endswith(".md")
    rs = path.endswith(".rs")
    fence = False
    hd = None
    for ln in text.splitlines():
        if hd is not None:                              # ⑧ 在 heredoc 体里 ⇒ 全跳过
            if ln.strip() == hd:
                hd = None
            continue
        if md:
            if re.match(r'^\s*(```|~~~)', ln):          # ⑥ 围栏翻转（⚠️ 单引号：见上面那条注释）
                fence = not fence
                continue
            if fence:
                continue
            body = ln
        else:
            k = "//" if rs else "#"                     # 只扫注释那一截
            ci = ln.find(k)
            if ci < 0:
                continue
            m = re.search(r"<<-?\s*['\"]?([A-Za-z_][A-Za-z0-9_]*)", ln[:ci])
            if m:                                       # ⑧ heredoc **起点**只可能在代码里
                hd = m.group(1)
                continue
            body = ln[ci + len(k):]
        for t in hits_of(body):
            print("%s\t%s" % (path, t))

for f in ls("*.md", "*.sh", "*.py", "*.rs"):
    scan(f)
PY

# ── ② 判：每个目标**在它自己那个目录里**存在吗 ─────────────────────
#   ⚠️ 这一段**不加管道**（`while` 在管道里 = 子 shell ⇒ 改不了外面的 bad ✗）——
#      原来那段就是为这个才写了 `/tmp/check-docs-bad` 的绕法；现在直接数就行 ✓
n_files=0
while IFS="$(printf '\t')" read -r f target; do
    [ -n "$f" ] || continue
    if [ "$f" = "__FILE__" ]; then
        n_files=$((n_files + 1))
        continue
    fi
    dir=$(dirname "$f")
    # 相对本文件所在目录解析
    if [ "$dir" = "." ]; then p="$target"; else p="$dir/$target"; fi
        # ⚠️ 移植改动（1 行）：上游原来在这里做「归一化 ./ 与 a/../b」—— 那一段在
        #    **连着两个 `../`** 时会算错（把第二个 `..` 当成「上一级的名字」）⇒ 少弹一级
        #    ⇒ 对 `../../…` 那种形状【误报】。⭐ 正解：什么都不做 —— `[ -e ]` 自己会解 `..`。
        #    ⛔ 别指望"写个更好的归一化"，那正是这一类 bug 的来源。
    if [ ! -e "$p" ]; then
        printf '  ❌ %s\n       指向不存在的：%s\n' "$f" "$target"
        bad=$((bad + 1))
    fi
done < "$HITS"
rm -f "$HITS"

echo
if [ "$bad" = 0 ]; then
    printf '  ✅ %s 个文件（.md/.sh/.py/.rs），链接都指得到实物\n' "$n_files"
else
    printf '  ⚠️ 有 %s 处链接指向不存在的文件 —— 多半是**改了名字/搬了目录**忘了跟\n' "$bad"
    exit 1
fi
