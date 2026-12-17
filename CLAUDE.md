# 这不是文档，是指针

## ⭐ 这个工程是什么（**一句话，先说清角色**）

⭐ **消费者**：**一个具体场景 + 一个具体物理载体**（硬件照 **OpenMicroDuck** 做的：Radxa Zero 3W + HD1910 × 15）。
⛔ **不是平台** —— 平台是 `radxa_platform` · `agent_platform` · `train_platform` 那三个。

## ⛔ 核心约束（开工前先看这一节）

| # | 约束 | 为什么 |
|---|---|---|
| **1** | ⛔ **不许引用那三个平台**（没有 submodule · 没有路径依赖 · 没有运行时链接） | ⭐ 用户 2026-12-14 定的：**平台 → 消费者是【单向】的** —— 消费者**移植**（拿走组件与生成物） |
| **2** | ⭐ **唯一例外是 `train_platform`**：它**读**本仓库（`body.yaml` 等） | 那条边的方向是**反过来**的 —— 见 [D-010](../train_platform/cmemory/10-决策日志.md) |
| **3** | ⭐ **移植要留台账**（[`ported/README.md`](ported/README.md)）：来源 · commit · **改了哪些行** · 许可 | ⛔ **不记"改了什么"，下次就跟不上平台**；而"移植 vs 分叉"的分界线就在那一列 |
| **4** | ⛔ 密钥不进版本库 | 照抄三个平台 |

⚠️ **第 1 条的含义**：平台修了 bug，**本仓库的那份不会自动跟** —— 那是单向的代价，
所以 `ported/` 那张表是**唯一**的对账手段（[D-010](../train_platform/cmemory/10-决策日志.md) 的"代价"栏写着）。

## ⭐ 这具载体的事实住在哪

| 想看 | 去哪 |
|---|---|
| ⭐ **这具载体的全部事实**（15 关节 · ID · 符号 · 零位 · 限位 · 契约形状 · 哪块板） | [`body.yaml`](body.yaml) —— ⚠️ 那条 `conflicts` 和 `unverified` 是**现在的真实状态**，不是占位 |
| ⭐ **它的【形状】是谁定的** | `~/train_platform/bodies/README.md`（平台拥有 schema） |
| **怎么判它** | `cd ~/train_platform && make check-body BODY=~/SuperDuck/body.yaml WIRE=~/microduck/duck-ipc-proto/src/lib.rs` |
| **从哪个平台拿了什么** | [`ported/README.md`](ported/README.md) |

## 真相优先级（一条能背的 · 照抄平台）

```
实时系统  >  配置文件  >  cmemory/  >  推测
```

⚠️ **冲突时：先核对现实，再更新记忆；不要用记忆覆盖现实。**
🧪 本仓库第一条就撞上了这条：`body.yaml` 里那条 ⚔️ 矛盾（**两处证据对不上**），
而**只有人能解** —— 那正是"配置文件 > cmemory"的意义。

## 目录（**只有这些** · ⛔ 空壳不造）

```
SuperDuck/
├── CLAUDE.md / AGENTS.md    ← 本文件 + 给别的工具的指针
├── Makefile                 ← ⭐ **入口**：`make check`（三段）· ⚠️ `make help` 是**从 `## ` 现生成**的
├── body.yaml                ← ⭐ 这具载体的事实（形状由平台定）
├── machine-state.yaml       ← ⭐ **这台机器【现在】的样子**（⚠️ 与 body.yaml 不同 —— 见移植规约 ①）
├── machine.d/               ← ⭐ **这台机器/这个消费者的【值】**（2026-12-16 加）
│                              形状由上游定：`MACHINE_D` 叠加目录，systemd drop-in 那套
│                              ⚠️ 它**必须在 runtime/ 之外** —— 那里面是逐字快照
├── cmemory/                 ← 给 AI：00-index · 01-准则 · 02-这台机器 · 10-决策日志 · 11-当前焦点
├── docs/                    ← 给人：真机验证方案（S0–S5 阶段表 · 判据 · 前置）
├── ported/                  ← ⭐ 移植台账 + 与平台的**往来**（回传单/回执 —— 见那里的 §六·一）
├── runtime/                 ← ⭐ `radxa_platform` 的**逐字快照**（R 判据 = 差 0）+ `docs/` + `cmemory/`
├── tools/                   ← 本仓库自己的脚本（`check-machine.py`）
├── bringup/                 ← ⚠️ **只有 README**：四条检查与中位标定的流程/判据（脚本等前置）
├── runs/                    ← ⚠️ **只有 README**：一次实验的账的格式（第一条账等 S1）
└── ⛔ **还没建**（各自的前置没齐 —— 见 cmemory/11 第三节与 D-004）
    ├── verdicts/            ← 判据脚本（要**对着真机**跑 ⇒ 等 radxa 的控制面）
    ├── scenarios/           ← ⭐ 脑边场景（`body.yaml` 的 `scenario.from` 指着它 —— ⚠️ 还没写）
    └── app/                 ← 应用逻辑（最后的事：S4/S5 之后）
```

## 上游（⛔ 只读 · ⭐ 而且**只有 train_platform 那条边是"它读我"**）

- `~/train_platform` —— ⭐ **平台读本仓库**（唯一的双向边）；schema 与判据都在它那儿
- `~/radxa_platform` · `~/agent_platform` —— ⛔ **只读**，移植来源
- `~/microduck` · `~/work/microduck_rl` —— ⛔ 只读，参考实现与训练侧（名字表与 HOME 帧的出处）
