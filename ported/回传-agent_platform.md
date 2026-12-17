# 回传单 · `agent_platform`

> ⭐ **这份是"消费者 → 平台"的那条边**（同 [`回传-radxa_platform.md`](回传-radxa_platform.md)；
> 方向规则见 `~/train_platform/cmemory/10-决策日志.md` 的 **D-010** 与 `agent_platform/cmemory/01-准则与工作方式.md` 的「零」）。
>
> **开单人**：`SuperDuck`（第一个消费者）· **日期**：2026-12-15
> **对着的上游**：`agent_platform`（本地 `~/agent_platform`，`device/src/scenario.rs` 316 行）
> **目标**：⭐ **消费者「只加一个场景」= 只加一个数据文件，⛔ 一行代码不写。**

---

## 〇、为什么会开出这份单子

⭐ 用户 2026-12-15 说 —— *"消费者只需要根据自己需要**添加新的场景**就可以"*。

🧪 **实测：这句话在脑边今天不成立。** 平台里"场景"有三义，只有一义是"加数据"：

| # | 场景 | 住在哪 | 形状 | 消费者"加一个"要做什么 |
|---|---|---|---|---|
| **1** | **部署场景** —— 这张卡装哪些模块 | `radxa_platform/board/scenarios/*.conf`（8 个）+ `--spec` 时序判据 | ⭐ **数据** | ✅ **加一个 `.conf`** —— 已经是你要的形状 |
| **2** | **人格 + 工具表** —— 这个身体会什么 | ⛔ `agent_platform/device/src/scenario.rs`（316 行） | ⛔ **源码里的函数与常量** | ⛔ **改平台源码** —— 与你要的相反 |
| **3** | **应用场景** —— 这个消费者是谁 | ⚠️ `SuperDuck/body.yaml` 有个槽 `scenario.tools` | ⚠️ **空的**（`tools: []`，note 写着"还没定"） | ⛔ 没有地方可加 |

⭐⭐ 而 `agent_platform/cmemory/13-组件清单.md §5` **自己已经把第 2 条标成"⚠️ 有一件事还没定"**，三个选项：

| | 做法 | 代价 |
|---|---|---|
| **A**（现状） | 消费者在自己的 `brain-device` 里改 `scenario.rs` | ⛔ **每接一个产品动一次库** |
| **B** ⭐ | `scenarios/<名字>.toml`，库只读它 | 要定格式 + 校验 |
| **C** | 消费者自己注册一个表 | API 变复杂 |

⭐ §5 的**建议是"先照 A 交出去，等真的出现第三个消费者再上 B"** —— ⚠️ **那是按"消费者很少"估的。**
而用户的设计里**消费者是活跃的一方**（在消费者端迭代、沉淀、回传）⇒ **那个估计不成立，该直接上 B。**

---

## 一、⭐ 拦路的那一处：`&'static` 是**写进类型系统**的

`core/src/port.rs`：

```rust
pub struct ToolSpec {
    pub name:   &'static str,
    pub desc:   &'static str,
    pub params: &'static [Param],       // ⛔ 'static
    pub kind:   ToolKind,
    pub estop:  bool,
}
pub struct Param { pub name: &'static str, pub desc: &'static str, pub kind: ParamKind, pub required: bool }
pub enum ParamKind {
    Num { min: f64, max: f64 },
    Pick(&'static [&'static str]),      // ⛔ 'static
    Text,
}
impl ToolSpec { pub fn param(&self, name: &str) -> Option<&'static Param> }   // ⛔ 连返回值都是
```

⇒ ⛔ **"运行时读 TOML"与现在的类型不兼容** —— 这不是"加一个 loader"的事。

### 三条路

| | 做法 | 改动面 | 代价 |
|---|---|---|---|
| **a · 改 owned** | `String` / `Vec<Param>` / `Pick(Vec<String>)` | `core/src/port.rs` 三个类型 + 访问器；⚠️ `Param` 现在 derive 了 `Copy`，`Pick(Vec)` 一上就没了 ⇒ 🧪 **34 处 `ToolSpec {` 构造点**跟着改 | ⛔ **动 `core`** —— 那是"换设备、换平台都不改"的那一层 |
| **b · `Box::leak` 驻留** | 读文件 → 泄漏成 `&'static` | ⭐ API 一字不改 | ⚠️ 内存泄漏（场景只加载一次，量小）；⭐ 但**机制不干净** —— "假装静态" |
| **c** ⭐⭐ **生成式** | 消费者写 `scenarios/<名>.toml`（数据）→ 平台工具**生成** `device/src/scenario_gen.rs`（静态字面量）→ 编译进去 | 生成器 + 把 316 行搬成数据 | ✅ **零运行时代价 · 零类型改动** |

---

## 二、⭐ 推荐 (c)，四条理由

**① 它就是这套体系已有的形状。** `train_platform/tools/make-body.py` 的头部写着：

> `# ⚠️ 由 train_platform/tools/make-body.py 生成 —— ⛔ 别手改；改 body.yaml 再重生成`

`scenarios/*.toml` → 生成 `scenario_gen.rs`，**与 `body.yaml` → `runtime.tsv`/`manifest.json` 是同一个动作**。

**② ⭐ 归属天然正确**：**生成器住平台 · 数据住消费者** —— 与 `body.yaml`（形状归 `train_platform`、值归消费者）一模一样。⛔ 不需要新发明一条归属规则。

**③ `&'static` 天然满足** —— 生成的代码里全是字面量，`core/src/port.rs` **一个字不用改**。

**④ 连带的那几个常量自动跟着走**：`KNOWN` / `DEFAULT_SCENARIO` / `MODES` / `GESTURES` 全由生成器产出 ⇒

- `services/agentd/src/main.rs` 里 `--scenario` 的**帮助文本**与报错里那串"样例只有 {}" —— **自动正确**（现在是 `KNOWN.join(" / ")`）
- 🧪 `device/src/llm_http.rs:688` 那条测试（`assert_eq!(list.len(), crate::scenario::MODES.len(), "enum 应该就是那张白名单")`）—— ⚠️ 它**还硬编码了 `robot_set_mode` 和 `stand`**（都是小小白那份的词）⇒ 要改成**对着"默认场景"**取，⛔ 不再硬编码名字

---

## 三、要动的文件清单

| # | 文件 | 改什么 | 量 |
|---|---|---|---|
| **1** | 🆕 `scenarios/README.md` | ⭐ **schema 的唯一拥有者** —— 照 `train_platform/bodies/README.md` 的形状（字段表 · 判据 · 退出码 · 盲区） | 新 |
| **2** | 🆕 `tools/make-scenario.py` | 读一个**数据目录** → 生成 `device/src/scenario_gen.rs`；⭐ **判据是前置**（不过就不生成，照 `make-body.py`）；⭐ 带 `--check`（生成物与数据一致吗） | 新 |
| **3** | 🆕 `scenarios/sample/{xiaoxiaobai,microduck}.toml` | 把现有 316 行**搬成数据**（两份样例） | 搬 |
| **4** | 🆕 `device/src/scenario_gen.rs` | ⛔ **生成的，不进人工编辑**；头部带"别手改" | 新 |
| **5** | `device/src/scenario.rs` | ⚠️ 从"两份手写样例"缩成**转发层**：`pub use crate::scenario_gen::*;` + 保留那几段**设计注释**（为什么这一层存在 · 方案 C · 那次实测） | ⚠️ 316 → ~20 行 |
| **6** | `device/src/lib.rs:55` | `pub mod scenario;` 旁边加一行 `mod scenario_gen;` —— ⭐ 其余（63–65 的 `pub use`）**一个字不用改** | **1 行** |
| **7** | `core/src/port.rs` | ⭐ **不用改**（(c) 的全部好处） | **0** |
| **8** | `core/src/tools.rs` | ⛔ **一个字不改**（`check-layers.sh` 的 D 条钉着它） | **0** |
| **9** | `services/agentd/src/eval.rs` | ✅ **不用改** —— 🧪 实核：`Case::needs` 是**按工具名挑**的（`.all(\|t\| tools.iter().any(\|x\| x == t))`），**本来就与场景名无关** | **0** |
| **10** | `services/agentd/src/main.rs:179` | 报错里那句 `见 device/src/scenario.rs` → `见 scenarios/` | **1 行** |
| **11** | `device/src/llm_http.rs:688` | 那条测试改成对着**默认场景**取白名单，⛔ 去掉硬编码的 `robot_set_mode` / `stand` | ~3 行 |
| **12** | 🆕 `tools/check-scenario.sh` | 数据侧判据（见 §五） | 新 |
| **13** | `tools/check-layers.sh` | D/E 条**继续管用**（生成物在 `device/`，⛔ 不在 `core/`）；⭐ 建议加一条：**生成物里不许出现【别的场景】的词汇** | 小 |
| **14** | `Makefile` | `make scenario`（生成）· `make check-scenario`（判据）—— 照 `check-features.sh` 那种挂法 | 小 |

---

## 四、数据长什么样（schema 草案 —— ⭐ 最终由 `scenarios/README.md` 定）

⚠️ **一条关键事实**：`Catalog::new(body_hint, body_tools)` **已经自动拼上平台那三件**
（`robot_get_status` / `memory_save` / `recall`，见 `core/src/tools.rs`）
⇒ ⭐ **消费者那份数据里只用写"这个身体会的"，⛔ 不用重复平台能力。**

```toml
# SuperDuck/scenarios/superduck.toml
name    = "superduck"       # ⭐ 就是 --scenario 的值
default = true              # 是不是 DEFAULT_SCENARIO

[persona]
name     = "小鸭子"          # ⭐ 产品名叫什么，消费者自己定
text     = "……"             # 给模型看的散文
can_move = true             # ⛔ 关掉时，提示词里不许出现"你可以走路"这类话

# ⛔ 不许为空 —— core/src/tools.rs 写着："空着的话模型不知道自己的身体长什么样，会开始编"
body_hint = "我是一只桌面上的小鸭子机器人：两条腿、一个能点/能转的头、一张嘴……"

[[tools]]
name  = "robot_walk_short"   # ⚠️ 动作名由**场景**定，core 不认识
desc  = "……"                # ⭐ desc 也是给模型看的提示词（实测过：写不清楚它就不调）
kind  = "body"               # ⛔ 只许 body —— status/remember/recall 是平台能力，由平台拼
estop = false

  [[tools.params]]
  name = "vx"
  desc = "前后：正数向前，负数向后（-1..1 的比例）"
  type = "num"
  min  = -1.0
  max  =  1.0
  required = false

  [[tools.params]]
  name = "mode"
  desc = "要切到哪个模式"
  type = "pick"
  values = ["stand", "walk"]   # ⭐ 这就是原来的 MODES / GESTURES，变成内联数据
  required = true

[[tools]]
name  = "robot_estop"
desc  = "急停：立刻卸力。"
kind  = "body"
estop = true                  # ⭐ 有且只有一个（见 §五 S4）
```

⭐ **生成器读一个目录**（`make-scenario.py <目录> --out <文件>`）——
平台拿它生成**自己那两份样例**，消费者拿它生成**自己那一份**。⛔ 不是两套代码。

---

## 五、判据：`tools/check-scenario.sh`（照 `check-body.py` 的形状）

| # | 判据 | 为什么（出处） |
|---|---|---|
| **S1** | schema 齐（`name` / `persona` / `body_hint` / `tools[]`） | 缺一项模型就会开始编 |
| **S2** | ⭐ **`body_hint` 非空** | `core/src/tools.rs`：*"⛔ 它不能为空：空着的话模型不知道自己的身体长什么样，会开始编"* |
| **S3** | ⭐ **`can_move = false` 时不许有 `kind="body"` 的工具** | 否则就是那条坑的**反向**：*"提示词里写着能走路、工具表里却没有走路工具 ⇒ 会让模型开始编"*（`Persona`/`Catalog` 的注释里写着这一条） |
| **S4** | ⭐ **`estop` 工具存在且唯一** | `ToolSpec.estop` 的注释：*"⛔ 永远不许被裁掉"* |
| **S5** | `name` 不与同目录里别的场景重名 | `KNOWN` 的生成要能判重 |
| **S6** | ⚠️ 退出码 **0 / 1 / 3** 三档（3 = **"判据还没成立"**） | 照 `check-body` 那条：**"坏了"和"还没量"是两件事**，⛔ 别混成一个码 |
| **S7** | ⭐ **生成物与数据一致**（`make-scenario.py --check`） | 否则会出现"改了 toml 忘了重生成"—— 而症状是**行为不对但不报错**（同 `core` 里那句"错了不会响，只会读歪"） |

---

## 六、⭐⭐ 一个更大的收获：`body.yaml` 里那个空槽**就是它**

🧪 `SuperDuck/body.yaml` 第 155 行（一直空着）：

```yaml
scenario:
  tools: []
  note: "⚠️ 还没定：这台身体能做什么（大脑边的工具表）"
```

而 `agent_platform` 的 `Catalog.tools` **就是"大脑边的工具表"**。

⇒ ⭐⭐⭐ **它们一直是同一个东西 —— 一边空着，一边在源码常量里。**

接上之后，`train_platform/cmemory/02-躯体契约.md §六` 那条 **M0「三边同源」** 才成立：

| 边 | 形状（归平台） | 值（归消费者） | 现状 |
|---|---|---|---|
| **训练边** | MJCF 的 schema | MJCF（几何 · 惯量） | ⛔ **生成不了**（那是 CAD 的事） |
| **运行时边** | `runtime.tsv` 的 schema（`train_platform/bodies/README.md`） | `body.yaml` 的 `joints` | ✅ **已有** |
| **大脑边** | `scenarios/README.md` 的 schema | `scenarios/<名>.toml` | ⛔ **今天断在源码常量里** |

### 6.1 ⭐ 建议：**一处真相 = `scenarios/<名>.toml`**

`body.yaml` 的 `scenario.tools` **改成引用它**（⛔ 不复制）——
⭐ 因为 `body.yaml` 里**已经有这个先例**：

```yaml
sim:
  mjcf: ~/work/microduck_rl/src/.../robot_groundcontact.xml
  note: "⛔ 本工程不复制它 —— 那是训练侧的东西"
```

⇒ `scenario: { from: scenarios/superduck.toml }`，`train_platform` 读消费者那份 `body.yaml` 时**顺着引用去读那个文件**。
⛔ 否则就是"身体的工具表写第二遍" —— 正是 `02-躯体契约.md §一` 那个病（🧪 那边核出来是 **6 处**）。

---

## 七、⚠️ 这份单子自己的盲区（如实写）

| 盲区 | 说明 |
|---|---|
| ⚠️ **schema 是草案** | 字段名照着 `core/src/port.rs` 的类型倒推的。⚠️ **最终由 `scenarios/README.md` 定** —— 那份一旦立起来就是权威，本单子的 §四 只当输入 |
| ⚠️ **`MODES`/`GESTURES` 的归属** | 它们现在只是"构造 `ParamKind::Pick` 用的白名单" ⇒ 建议内联进 `values = [...]`。⚠️ 但 `llm_http.rs:688` 那条测试在引用 `crate::scenario::MODES` ⇒ **要么生成器照样导出 `MODES`，要么改那条测试**（§三 第 11 行） |
| ⚠️ **样例场景编译不编译进去** | 消费者那份 `scenario_gen.rs` 里**要不要带上平台的两份样例**？⚠️ 带上则 `--scenario microduck` 在消费者里也能跑（利于对照），不带则更干净。**这一条要那边拍** |
| ⛔ **`make eval` 的用例集** | `13-组件清单.md §5` 还挂着另一个"要你定"：**用例集归谁**。⚠️ 本单子**没碰它** —— 但 `eval.rs` 的 `CASES` 里硬编码着 `robot_walk`/`duck_walk` 这些工具名，场景改成数据之后**它们仍然对得上**（`needs` 是按工具名挑的，✅ 实核过） |
| ⛔ **没跑过任何一条** | 全是只读分析（`grep` / `sed`）。**§三 那 14 项一项都没落** —— 那边要真跑一遍，红绿两边都验 |
