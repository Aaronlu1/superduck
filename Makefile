# SuperDuck —— **消费者自己的入口**
#
# ⭐ 一条命令把"这个消费者还是好的"证明一遍。判据一律是**退出码**，⛔ 不靠人眼
#    （同三个平台；`check` 的形状也照它们：**一个目标一段，任何一个红了整体就红**）。
#
# ⛔⛔ **它只跑本仓库的东西** —— **不调平台的判据**。
#     为什么：**方向不允许**。那条规则是「**平台读消费者**」（平台那边跑
#     `make check-body BODY=~/SuperDuck/body.yaml` / `make check-consumer CONSUMER=~/SuperDuck`）；
#     ⛔ **消费者不许引用平台** ⇒ 本仓库的 Makefile 里**一个平台路径都不许有**。
#     ⇒ 所以这里跑的是"**移植进来的 + 本仓库自己写的**"那两类。

.PHONY: help check imported machine syntax deployed clean

help:  ## 显示所有命令
	@echo "  ⭐ 开工自检：make check = 三段（移植进来的判据 · 这台机器 · 脚本语法）"
	@echo ""
	@awk 'BEGIN{FS=":.*## "} /^[a-zA-Z_][a-zA-Z_-]*:.*## /{printf "    make %-12s %s\n", $$1, $$2}' $(MAKEFILE_LIST)
	@echo ""
	@echo "  ── ⛔ 平台那几条判据在【平台】跑（方向不允许反过来）："
	@echo "      cd ~/train_platform && make check-body      BODY=~/SuperDuck/body.yaml WIRE=…"
	@echo "      cd ~/train_platform && make check-consumer  CONSUMER=~/SuperDuck"
	@echo "      cd ~/train_platform && make check-freshness CONSUMER=~/SuperDuck   # ⚠️ 退出 3 = 该看一眼"
#
# ⭐⭐ **这一段是【生成的】，⛔ 不是手抄的**（2026-12-16 · 同行给的解法）：
#    🧪 现场：`syntax` 那句说明原来**存在两份**（这个 `help` 里一份 · 那个目标的 `## ` 里一份）——
#       我改了 `## ` 那份，**`make help` 里还是旧的** ⇒ ⛔ 又一次"同一句话两份"。
#    ⭐ 同行的解法（他们那边**结构性免疫**）：`make help` **从 `## ` 注释现生成** ⇒ 全仓那句话**只有一份**。
#    ⭐⭐ 而这**正是本仓库自己那套**：**能生成的别手抄**（同 `make-body.py` 的 BANNER：
#       *"⛔ 别手改；改 body.yaml 再重生成"*）⇒ ⛔ 我们手抄了一份生成物。
#    ⚠️ 所以下面那几行"平台判据"的说明**留在手写区**（它们是 `help` 自己的内容，⛔ 不是某个目标的描述）；
#       ⭐ 而每个目标那一行**必须**来自它的 `## `。

check: imported machine syntax  ## ⭐ 开工自检（三段：移植进来的判据 · 这台机器 · 脚本语法）
	@echo ""
	@echo "✅ check 全过"
	@echo ""
	@pin=$$(awk '/^ *commit:/{print $$2; exit}' ported/ledger.yaml); \
	 pdate=$$(awk '/^ *date:/{print $$2; exit}' ported/ledger.yaml); \
	 if [ -n "$$pin" ]; then \
	   echo "  ℹ️ 台账的 pin：$$pin（$$pdate 那天拿的）"; \
	   echo "     ⛔⛔ **这一行不是「新鲜度」信号** —— 上游可能【同一天】又动了好几笔"; \
	   echo "        （🧪 本仓库实测过：pin 是当天拿的，而上游同一天又走了 9 笔）"; \
	   echo "     ⭐ 要知它落后没有，只有跑：cd ~/train_platform && make check-freshness CONSUMER=~/SuperDuck"; \
	   echo "     ⭐ 这一行的用处只有一个：把「该去看一眼」放上必经的路（⛔ 它给不出退出码，所以不是判据）"; \
	 fi
	@echo "  ℹ️ 板子那边（⭐ 同一条理由：放上必经的路）："
	@echo "     BOARD=<ip> make deployed   ← ⭐ 判据：板上跑的就是我要的那一版吗（要板子在线）"
	@echo "     make where / make drift    ← ⚠️ 提示：该烧哪张卡 · 板上多了什么（⛔ 它们故意不给退出码）"
#
# ⚠️⚠️ **为什么要有这段 ℹ️**（🧪 2026-12-16 · 同行指出的一条更通用的推论）：
#    ⭐ **"只要那个目标不在 `make check` 里，就没人会发现它烂"** ——
#    🧪 证据：本仓库的 `make ports` **从写下来那天就是坏的**（多行 heredoc，而 make 逐行交给 shell），
#       ⛔ 而它不在 `make check` 里 ⇒ **一直没人发现**。
#    ⭐ 而这条推论**直接打在本仓库自己的设计上**：`check-freshness` **故意**不在 `make check` 里
#       （[D-010](cmemory/10-决策日志.md)：落后是常态，⛔ 不该把开工自检染红）
#       ⇒ ⚠️ 它的"触发机制"原来只是 [11-当前焦点](cmemory/11-当前焦点.md) 里**手写**的一行 ——
#          ⭐ **而那一行只有【重移植时】才更新** ⇒ 循环：不跑 F 就不会重移植，不重移植就不会更新那行 ✗
#    ⇒ ⭐ 所以这里补一个**算出来的**提示（⛔ 不是判据：它没有上游信息，⛔ 给不出退出码）。
#       它**读的是台账**（一个事实）⇒ **不会烂**，而且它**每次 `make check` 都出现**（在必经的路上）✓
#    ⭐ 一句话：**判据要机械，指针要【长在必经的路上】。**
#
# ⭐⭐ **一段自我对照（2026-12-16 · 值得留着）**：这段 ℹ️ 的**第一版**我写的是
#    「台账的 pin：b34d071（2026-12-16 · **0 天前**）」—— ⚠️ **那个"0 天前"读起来像"很新鲜"**，
#    而 🧪 **当时的真实状态是：落后 9 个提交**（上游**同一天**又动了 9 笔）。
#    ⇒ ⛔ **我造了一个"看着像信号、其实不是"的东西** —— ⭐ **而那正是我几分钟前刚写进
#       [`cmemory/01-准则`](cmemory/01-准则与工作方式.md) §四·五 的那条形状**
#       （「看着做了 X、其实没做」比「没做 X」更坏）。
#    ⭐ 改法：**把那句话删掉，改成它真正能担保的事** —— 打印**事实**（拿的那个 sha 和那天），
#       ⛔ **不暗示新鲜度**，并**明说"要知道就得去跑 F"**。
#    ⭐ 教训：**一个提示如果会被读成信号，那它就得先当判据那样要求自己。**

imported:  ## ① 移植进来的六段（⛔ 不重做，它们就是本仓库的判据了）
	@echo "== ① 移植进来的判据（runtime/tools/）=="
	@bad=0; for s in check-docs check-refs check-quotes check-models check-layers check-portability; do \
	   printf "  %-22s " "$$s"; \
	   if sh runtime/tools/$$s.sh >/tmp/sd-$$s.log 2>&1; then echo "✅"; \
	   else echo "❌（看 /tmp/sd-$$s.log）"; tail -3 /tmp/sd-$$s.log | sed "s/^/      /"; bad=1; fi; \
	 done; [ $$bad = 0 ] || exit 1

machine:  ## ② 这台机器：定义 ↔ 现状
	@echo "== ② 这台机器（body.yaml ↔ machine-state.yaml）=="
	@python3 -I tools/check-machine.py

syntax:  ## ③ 脚本语法（⚠️ 那 48 个 .sh 全在 runtime/ —— 本仓库自己只有 1 个 .py）
	@echo "== ③ 脚本语法（shell + python）—— ⚠️ 查的多半是【移植来的】=="
#
# ⚠️⚠️ **这个目标的标题原来写的是「③ 本仓库【自己的】脚本语法」—— ⛔ 那是假的**：
#    🧪 2026-12-16 量过：**48 个 `.sh` 全部在 `runtime/` 下**（= 上游的），
#    11 个 `.py` 里**只有 1 个**是本仓库自己的（`tools/check-machine.py`）。
#    ⇒ ⭐ **它是被上面那条正向规矩【照出来】的** —— 那句"这 48 个 .sh（工作区里的）"一写上，
#      "本仓库自己的"这个说法当场就站不住了。
#    ⭐⭐ **这就是那条规矩的第一个收益**：⛔ 不是"提醒了我一次"，
#       ⭐ **是把一个我一直照着一个错标签在理解的东西，变成了一个数。**
#    ⚠️ 那还要不要查上游那些？要 —— 它抓的是"**这一份副本坏了**"（同 R 判据那条思路：
#       内容一致不等于能跑）。但⛔ 别再管它叫"本仓库自己的"。
	@n=0; bad=0; for f in $$(git ls-files --cached --others --exclude-standard '*.sh'); do \
	   n=$$((n+1)); \
	   if head -1 "$$f" | grep -q '^#!.*bash'; then bash -n "$$f" || bad=1; else sh -n "$$f" || bad=1; fi; \
	 done; \
	 [ $$bad = 0 ] && echo "  ✅ shell 语法 OK —— **这 $$n 个 .sh**（工作区里的，⛔ 不含 /tmp 与 .gitignore 里的）" \
	               || { echo "  ⚠️ shell 有语法错误（查了 $$n 个）"; exit 1; }
	@n=$$(git ls-files --cached --others --exclude-standard '*.py' | wc -l); \
	 python3 -I -c "import ast,sys; [ast.parse(open(f,encoding='utf-8').read(), f) for f in sys.argv[1:]]" \
	 $$(git ls-files --cached --others --exclude-standard '*.py') \
	 && echo "  ✅ python 语法 OK —— **这 $$n 个 .py**（工作区里的，⛔ 不含 /tmp 与 .gitignore 里的）" \
	 || { echo "  ⚠️ python 有语法错误（查了 $$n 个）"; exit 1; }
#
# ⭐⭐ **为什么那两句现在带上了【数】和【范围】**（🧪 2026-12-16 · 同行给的正向规矩）：
#    ⛔ 原来它们只打「✅ shell 语法 OK」—— ⭐ **读起来像"全查过了"**，
#    而它真正的意思是「**工作区里那 N 个**」（⚠️ 而且我们**刚扩过那个范围**，见下）。
#    ⭐ 同行的惯例（他们自查时举的三例）：`drift.sh` 的"按那份忽略清单的口径" ·
#       `check-docs` 的"N 个文件（.md/.sh/.py/.rs）" · `check-image` 的"可以烧"**下一句就自限**。
#    ⭐⭐ **一句话**：**把「它管到哪儿」写进那一句本身** ——
#       ⛔ 这比"别造看着像信号的东西"（禁令）好用，因为它是**写的时候就能照着做的动作**。
#    🔁 见 [`cmemory/01-准则`](cmemory/01-准则与工作方式.md) §四·六。
#
# ⚠️⚠️ **`--cached --others --exclude-standard` 这三段不能省**（🧪 2026-12-16 实测出来的）：
#    ⭐ **本条**取文件走 `git ls-files` ⇒ 只写 `git ls-files '*.py'` 时，**未跟踪的文件是隐形的**。
#    🧪 现场：往 `tools/` 放一个**有语法错**的 `.py`：
#      · 未跟踪时 ⇒ 这一段报「✅ python 语法 OK」（⛔ 它根本没看那个文件）
#      · `git add` 之后 ⇒ 当场 SyntaxError ✗
#    ⭐ 修法就是这三段：`--cached`（已跟踪）+ `--others`（未跟踪）+ `--exclude-standard`（⛔ 不扫 .gitignore 里的）
#       ⇒ **连"写完立刻 git add"那个习惯都不需要了**（⭐ 习惯是第二位的，判据才是第一位）。
#    ⚠️⚠️ **更正本仓库第一版的说法**：我原来写的是"**所有**判据都走 `git ls-files`" —— 🧪 **错**。
#       逐条量过（`runtime/tools/` 六段）：
#         ⛔ **瞎的只有两处** —— `check-docs.sh`（`git ls-files '*.md'`）与**本段**
#         ✅ **看得见的** —— `check-refs`（glob）· `check-quotes`（`os.walk`）·
#            `check-models` / `check-layers` / `check-portability`（`find` / `grep -r`）
#       ⇒ ⭐ **只有两条要修，⛔ 别按"所有判据"去估工。**
#    ⚠️ 它**只保语法**，保不了"跑得起来" —— 真跑起来的错要靠别的判据（🧪 我写 J9 时
#       `Path` 没 import、`body_path.parent` 当成 Path 用，两个都是**语法没错、一跑就崩**）。
#
# ⚠️ 为什么 `.py` 用 `ast.parse` 而不用 `py_compile`：后者**会往盘上写 `__pycache__`**
#    （所以原来那段后面得跟一句 `find … rm -rf __pycache__` 收尾）。`ast.parse` 只解析、⛔ 不写盘。
#
# ⚠️ 为什么 `.sh` 要**按 shebang 分支**（🧪 2026-12-16 逐个形状量过 —— ⚠️ **我第一版把其中一半说错了**）：
#    ⛔ **不是"bash 专有语法一律拦得住"** —— 逐条量出来是两档：
#      ⛔ **拦得住**（dash 语法上就不成立）：数组 `arr=(1 2)` · `function f {}` · here-string `<<<`
#      ✅ **拦不住**（dash 把 `[[` / `((` **当普通命令名解析** ⇒ 语法没问题，**运行时才炸**）：
#         🧪 现场：`#!/bin/sh` + `[[ -n $X ]]` ⇒ `sh -n` **放行**，真跑才报 `[[: not found`
#    ⭐ 反引号那一档（🧪 逐个量过）：**成对 + 里面带括号**（`` `f()` ``）⇒ `bash -n` 放行、**`sh -n` 拦**；
#       成对 + 普通命令名 ⇒ **两个都放行**（⭐ 那是对的，它是合法语法）；**不成对** ⇒ 两个都拦。
#    ⭐⭐ **一句话的判据**：**语法判据只拦得住"解析不了"的那一类** ——
#       "**解析得了、但跑不了**"的（`[[` · 双引号里成对的反引号会被真执行）**原理上不归它管**，
#       归引号纪律（见 `cmemory/01-准则` §四），⛔ 别指望这一段替你兜。

deployed:  ## ⭐ 判据：板上跑的就是我要的那一版吗（要板子在线 · ⚠️ 故意不在 make check 里）
#
# ⭐ 为什么它是一段判据，而 `make where` / `make drift` 只是提示：
#    OTA 的账只有一条 —— 「谁，在什么时候，把哪一版写进去了」。
#    ⛔ 而这条账原来缺最后半句：`/etc/radxa-platform-release` 的 BIN_* **只在组镜像时写**，
#       场景包不含它、OTA 也不更新它 ⇒ **OTA 之后那个戳必然过期**（🧪 上游 verify-card.sh:66-93 自己记着）。
#    ⇒ 这个脚本**不看戳，看实物**：比【正在跑的机器】↔ `cache/prebuilt/`（口径同上游 check-image 的 sha 前 12 位）。
#    详见 [docs/OTA-设计.md](docs/OTA-设计.md) §二 性质 1 与 §三·甲。
#
# ⚠️ **为什么它不进 `make check`**：板子不在线是**常态**（现在就在外借）——
#    进了就会把开工自检永久染红，那正是 [D-010](cmemory/10-决策日志.md) 那条取舍（同 check-freshness）。
#    ⇒ 所以它的位置是这里 + `make check` 末尾那一行 ℹ️ 指针（指针长在必经的路上 ✓）。
	@BOARD="$(BOARD)" python3 -I tools/check-deployed.py $(ARGS)

ports:  ## ℹ️ 台账现状（不是判据，是给人看的）
	@awk '/^max_changed_lines:/{lim=$$2} /^  - component:/{c=$$3} /^    commit:/{s=$$2} /^    changed_lines:/{n=$$2} /^    kind:/{printf "    %-10s %-8s 改 %s 行  <- %s\n", c, $$2, n, s; t+=n; k++} END{printf "  ── %d 件 · Σ changed_lines = %d · 上限 %s\n", k, t, lim}' ported/ledger.yaml
# ⚠️⚠️ 上面原来是 `python3 -I - <<'PY' … PY` 的一个多行 heredoc —— 🧪 2026-12-16 发现**它一直是坏的**：
#    `make` 会把配方**逐行**交给 shell（不是整块给）⇒ heredoc 的第一行单独一跑，
#    体里的 `import yaml` 就成了**另一条命令** ⇒ `make: import: No such file or directory`。
#    ⭐ 教训同 [01-准则](cmemory/01-准则与工作方式.md)：**一个命令里层数多了就改走文件**——
#      ⛔ 这里是反过来用的：**能一行写完就别铺成多行**（make 的配方不是 shell 脚本）。
#    ⚠️ **而且它一直没人发现** —— 因为 `make ports` **不在 `make check` 里**（它是"给人看的"）。
#      ⭐ 这正是那条：**没进判据的东西会烂，而且烂得没人知道。**

clean:  ## 清缓存产物
	@find . -name __pycache__ -prune -exec rm -rf {} + 2>/dev/null || true
	@echo "  清完了"
