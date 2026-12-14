#!/usr/bin/env python3
"""这台机器判据：**`body.yaml`（这具载体的定义）↔ `machine-state.yaml`（这台机器【现在】的样子）**。

    python3 tools/check-machine.py        # 或 make machine

── 为什么这条判据要住在【消费者】里 ──────────────────────────────
⭐ 它是"**这台机器特有**"的（换一具载体就不成立）⇒ 按那条约束，它**该长在消费者里**，
⛔ 不该回平台去长（平台拥有的只有"形状"）。
⚠️ 而它的**另一边**在别处也查不到：`runtime/board/machine.conf` 那份 `ROBOTD_SERVO_IDS`
   在这具载体上说什么，⛔ 平台看不见。

── 它查四件事（各有名字）─────────────────────────────────────────
  M1 「读得进来」   两份文件都在 · 解得开 · 有必备字段
  M2 ⭐「装着的都在定义里」   `present` ⊆ `body.yaml` 的 `servo_id`
     ⛔ 多出来的就是"状态文件写了定义里没有的东西"（⚠️ 那要么是身体改过、要么是状态写错了）
  M3 ⭐「缺的都有解释」   `body.yaml` 有、`present` 没有的 ⇒ **每一个 ID 都要在 `absent` 里**，
     而且那一条要带 `why` + `src` —— ⛔ **不许"缺了但不说为什么"**
     （⭐ 这就是"这具身体有 15 个关节"与"这台机器现在只装着 10 个"这两件事的分界线）
  M4 「状态里的 ID 都对得到名字」   `present` 的每个 ID 在 `body.yaml` 里查得到

── 退出码 ────────────────────────────────────────────────────
  0 = 四条全过 · 1 = 有 ❌ · 2 = **没在干活**（文件不在 / 解不开）
"""

import sys
from pathlib import Path

try:
    import yaml
except ImportError:
    print("  ⛔ PyYAML 装不上（同平台那条：⛔ 不静默降级）")
    sys.exit(2)

EXIT_OK, EXIT_HARD, EXIT_IDLE = 0, 1, 2


def load(path):
    try:
        return yaml.safe_load(path.read_text(encoding="utf-8"))
    except OSError as e:
        print(f"  ⛔ 没在干活：读不了 {path}：{e}")
        sys.exit(EXIT_IDLE)
    except yaml.YAMLError as e:
        print(f"  ⛔ 没在干活：{path} 解不开：{e}")
        sys.exit(EXIT_IDLE)


def main():
    root = Path(__file__).resolve().parent.parent
    ok, hard = [], []

    body = load(root / "body.yaml")
    state = load(root / "machine-state.yaml")

    # ── M1 读得进来 ────────────────────────────────────────────────
    ids_def = {j.get("servo_id"): j.get("name") for j in (body.get("joints") or [])}
    present = state.get("present")
    absent = state.get("absent") or []
    if not ids_def or not isinstance(present, list):
        hard.append(("M1 读得进来", "body.yaml 的 joints 或 machine-state.yaml 的 present 不对"))
    else:
        ok.append(("M1 读得进来",
                   f"定义侧 {len(ids_def)} 个关节 · 现状侧 now 装着 {len(present)} 个"))

    # ── M2 装着的都在定义里 ────────────────────────────────────────
    extra = [i for i in present if i not in ids_def]
    if extra:
        hard.append(("M2 装着的都在定义里",
                     f"⛔ 这些 ID 现在装着，但 body.yaml 里【没有】：{extra}"
                     " ⇒ ⚠️ 要么这具身体改过、要么状态文件写错了"))
    else:
        ok.append(("M2 装着的都在定义里", f"这 {len(present)} 个 ID 全都查得到定义"))

    # ── M3 缺的都有解释 ────────────────────────────────────────────
    missing = sorted(i for i in ids_def if i not in present)
    explained = set()
    for row in absent:
        if not row.get("why") or not row.get("src"):
            hard.append(("M3 缺的都有解释", f"有一行 absent 缺 why 或 src：{row}"))
        explained.update(row.get("ids") or [])
    unexplained = [i for i in missing if i not in explained]
    if unexplained:
        hard.append(("M3 缺的都有解释",
                     f"⛔ 这些 ID 定义里有、现在没装，而【没人说为什么】：{unexplained}"
                     " ⇒ ⭐ 而这两件事正是要分开的："
                     "**『这具载体有 15 个关节』≠『这台机器现在装着 15 个』**"))
    elif missing:
        ok.append(("M3 缺的都有解释",
                   f"缺 {len(missing)} 个（{missing}）· ⭐ 都有出处（"
                   + " · ".join(f"{r.get('why')} ← {r.get('src')}" for r in absent) + "）"))
    else:
        ok.append(("M3 缺的都有解释", "一个都不缺（⭐ 定义与现状一致）"))

    # ── M4 状态里的 ID 都对得到名字 ────────────────────────────────
    nameless = [i for i in present if not ids_def.get(i)]
    if nameless:
        hard.append(("M4 状态里的 ID 都对得到名字", f"这些 ID 对不到名字：{nameless}"))
    else:
        ok.append(("M4 状态里的 ID 都对得到名字",
                   " · ".join(f"{i}={ids_def[i]}" for i in present[:4]) + " …"))

    for n, t in ok:
        print(f"  ✅ {n}：{t}")
    for n, t in hard:
        print(f"  ❌ {n}：{t}")
    print()
    if hard:
        print(f"  ❌ {len(hard)} 条判据挂了（退出码 1）")
        sys.exit(EXIT_HARD)
    print(f"  ✅ 四条全过 —— ⭐ 定义 {len(ids_def)} 个关节 · 现在装着 {len(present)} 个 · "
          f"差 {len(missing)} 个（**都有解释**）")
    sys.exit(EXIT_OK)


if __name__ == "__main__":
    main()
