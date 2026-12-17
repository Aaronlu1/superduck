#!/bin/sh
# run-judge.sh —— ⭐ 跑一段判据，**默认只打一行摘要**；失败（或 `V=1`）才打全文 · [D-052]
#
# 用法：  sh tools/run-judge.sh <段名> <命令...>
#   sh tools/run-judge.sh "分层体检" sh tools/check-layers.sh
#   V=1 sh tools/run-judge.sh "分层体检" sh tools/check-layers.sh    # 要全文（排查用）
#
# ── 为什么要有它（2026-12-16 量的）──────────────────────────────
#   🧪 `make check` 的输出 **162 行**，其中 **85 行（52%）是解释性文字** ——
#      而每次开工都要读那一整段 ✗。⇒ ⭐ **把【信号】和【说明】分开**：
#      默认一段一行（带它自己的关键数 ✓），**说明**只在需要时出现 ✓
#   ⭐ 摘要**不在这里另写**：取该段**自己最后一句带 ✅ 的行** —— 判据说什么就报什么 ✓
#      （🔁 同"一个机制只有一页拥有它"：这里只是**转述**，⛔ 不是第二处判定 ✓）
#   ⚠️ 失败时**全文照打** —— 那时候细节才是要读的东西 ✓（⛔ 不许"失败了还只给一行" ✗）
#
# ⭐⭐ 它顺带就是那个**非 `make` 的入口**（CI 用）：退出码 = 那段自己的，**原样传出** ✓
#    （⚠️ 经 `make` 时会被压成 2 —— 见 01-准则「判据的退出码分档」✓）
set -u
NAME="${1:-}"
[ -n "$NAME" ] || { echo "用法：sh tools/run-judge.sh <段名> <命令...>" >&2; exit 2; }
shift
[ $# -gt 0 ] || { echo "用法：sh tools/run-judge.sh <段名> <命令...>" >&2; exit 2; }

OUT="$(mktemp)"
"$@" > "$OUT" 2>&1
rc=$?

if [ "$rc" -eq 0 ] && [ -z "${V:-}" ]; then
    SUM="$(grep '✅' "$OUT" 2>/dev/null | tail -1 | sed 's/^[[:space:]]*//')"
    SUM="${SUM#✅ }"        # ⚠️ 摘掉它自己那个 ✅ ⇒ 别印成两个（"✅ 段名 ✅ 那句话" ✗）
    [ -n "$SUM" ] || SUM="（这段没打 ✅ 行 —— 自己跑一遍看细节）"
    printf '   ✅ %-14s %s\n' "$NAME" "$SUM"
else
    if [ "$rc" -eq 0 ]; then printf '   ✅ %s（V=1 ⇒ 全文）\n' "$NAME"; else printf '   ❌ %s（退出码 %s ⇒ 全文）\n' "$NAME" "$rc"; fi
    sed 's/^/      /' "$OUT"
fi
rm -f "$OUT"
exit "$rc"
