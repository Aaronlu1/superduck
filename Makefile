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

.PHONY: help check imported machine syntax clean

help:  ## 显示所有命令
	@echo "  ⭐ 开工自检：make check = 三段（移植进来的判据 · 这台机器 · 自己的脚本语法）"
	@echo "    make imported  ① 移植进来的六段（radxa 那套 —— 它们现在是本仓库的）"
	@echo "    make machine   ② 这台机器：body.yaml（定义）↔ machine-state.yaml（现状）"
	@echo "    make syntax    ③ 本仓库自己的脚本语法（shell + python）"
	@echo "    make ports     ℹ️ 移植台账的现状（谁从哪来 · 改了几行）"
	@echo "    make clean     清缓存产物"
	@echo "  ── ⛔ 平台那两条判据在【平台】跑（方向不允许反过来）："
	@echo "      cd ~/train_platform && make check-body BODY=~/SuperDuck/body.yaml WIRE=…"
	@echo "      cd ~/train_platform && make check-consumer CONSUMER=~/SuperDuck"

check: imported machine syntax
	@echo ""
	@echo "✅ check 全过"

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

syntax:  ## ③ 本仓库自己的脚本语法
	@echo "== ③ 脚本语法（shell + python）=="
	@bad=0; for f in $$(git ls-files '*.sh'); do \
	   if head -1 "$$f" | grep -q '^#!.*bash'; then bash -n "$$f" || bad=1; else sh -n "$$f" || bad=1; fi; \
	 done; \
	 [ $$bad = 0 ] && echo "  ✅ shell 语法 OK" || { echo "  ⚠️ shell 有语法错误"; exit 1; }
	@python3 -m py_compile $$(git ls-files '*.py'); rc=$$?; \
	 find . -name __pycache__ -prune -exec rm -rf {} + 2>/dev/null; \
	 [ $$rc = 0 ] && echo "  ✅ python 语法 OK" || { echo "  ⚠️ python 有语法错误"; exit 1; }

ports:  ## ℹ️ 台账现状（不是判据，是给人看的）
	@python3 -I - <<'PY'
	import yaml
	d = yaml.safe_load(open("ported/ledger.yaml", encoding="utf-8")) or {}
	e = d.get("ported") or []
	print(f"  {len(e)} 件 · 上限 max_changed_lines = {d.get('max_changed_lines')}")
	print("  Σ changed_lines =", sum(int(x.get("changed_lines") or 0) for x in e))
	for x in e:
		print(f"    {x['component']:10s} {x['kind']:8s} 改 {x['changed_lines']} 行  ← {x['from']}@{x['commit']}")
	PY

clean:  ## 清缓存产物
	@find . -name __pycache__ -prune -exec rm -rf {} + 2>/dev/null || true
	@echo "  清完了"
