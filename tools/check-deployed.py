#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""板上运行的 == 我要的那一版吗 —— ⭐ 第一性原理那一条账的落点。

⭐ 为什么要有它（[docs/OTA-设计.md](../docs/OTA-设计.md) §二 性质 1）
    OTA 的账只有一条：**「谁，在什么时候，把哪一版写进去了」**。
    上游把"能改什么"做得很好（白名单默认拒绝 · 越界一个字节不动），
    ⛔ 但"**装完之后板上到底是什么**"没有锚：
      `/etc/radxa-platform-release` 的 `BIN_*` **只在组镜像时写**（tools/make-image.sh:571-595），
      场景包不含它（tools/make-scenario.sh:433-450），OTA 也不更新它
      ⇒ **OTA 之后那个戳【必然过期】**（🧪 verify-card.sh:66-93 自己记着这个：
        卡里 webd 已换成 6dbcbde4…，戳里还是 56756ee0…）。
    ⇒ 所以这个脚本**不看戳，看实物**。

⭐ 它和上游那两份的关系（⛔ 不是重造，是**换了个位置量**）
    · `tools/check-image.sh:162-178`  比的是【镜像 .img】 ↔ cache/prebuilt/   —— 宿主侧、烧之前
    · `tools/verify-card.sh:66-93`    读的是【戳】的 BIN_*（会过期 ⇒ 所以它"只报不判错"）
    · **本脚本**                       比的是【正在跑的机器】 ↔ cache/prebuilt/ —— ⭐ 活体那一格
    口径刻意**和 check-image 对齐**（sha256 前 12 位）：这样它和戳里的 BIN_* 能直接对，
    差几个也就是"**戳过期了多少**"。

⭐ 判据 / 提示 分开（本仓库那条纪律：**判据要机械，提示要长在必经的路上**）
    ✅ **判据**（进退出码）：二进制 / 运行库 / 内核模块 —— 它们都来自 `cache/prebuilt/`，
       "我要的那一版"是明确的 ⇒ 差一个就是差。
    ⚠️ **提示**（⛔ 不进退出码）：脚本 / unit / drop-in（它们来自**仓库工作区**，
       "工作区脏不脏"是另一件事，不该让这条判据替它说话）· 以及"戳过期了多少"。

退出码（照上游 verify.sh 的约定：2 = 环境/参数不对，⛔ 不是"板上有问题"）
    0 = 判据那部分全对    1 = 有差    2 = 跑不起来（板子/参数/ssh）

用法
    BOARD=<ip> make deployed                    # 从 runtime/cache/provision.env 拿默认
    python3 -I tools/check-deployed.py 192.168.71.63
    python3 -I tools/check-deployed.py --json   # stdout 只出一个 JSON（人看的那份走 stderr）
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent          # 仓库根（本脚本住 tools/）
PREBUILT = ROOT / "runtime" / "cache" / "prebuilt"     # ⭐ "我要的那一版" = 这里
PROVISION = ROOT / "runtime" / "cache" / "provision.env"

# ⭐ 这块**在板上**跑（上游那套的形状：ssh … 'bash -s' < 脚本，见 runtime/tools/verify.sh:10）
#    一次 ssh 取完所有事实 —— ⛔ 不逐文件来回问（那是 N 次往返 + N 次唤醒）
REMOTE = r'''
set -u
echo "KVER|$(uname -r)"
echo "RELEASE|/etc/radxa-platform-release"
sed -n 's/^/R|/p' /etc/radxa-platform-release 2>/dev/null || true
echo "SCENARIO|/etc/radxa-platform/scenario"
sed -n 's/^/S|/p' /etc/radxa-platform/scenario 2>/dev/null || true
emit() {  # emit <组> <文件>
    [ -f "$1" ] || return 0
    printf '%s|%s|%s|%s\n' "$2" "$(basename "$1")" \
        "$(sha256sum "$1" 2>/dev/null | cut -c1-12)" "$(stat -c %s "$1" 2>/dev/null)"
}
for f in /usr/local/bin/* /usr/local/sbin/*; do emit "$f" BIN; done
for f in /usr/lib/librockchip_mpp.so*;        do emit "$f" LIB; done
for f in "/lib/modules/$(uname -r)/updates"/*; do emit "$f" KO; done
'''


def die(msg, code=2):
    print(f"❌ {msg}", file=sys.stderr)
    sys.exit(code)


def resolve_board(arg):
    """板子地址：--board → $BOARD → runtime/cache/provision.env 的 STATIC_IP。
    ⚠️ 和上游同一个约定（runtime/tools/verify.sh:27-45），⛔ 不另发明一条。"""
    ip = (arg or os.environ.get("BOARD") or "").strip()
    user = "k"
    if PROVISION.is_file():
        env = {}
        for line in PROVISION.read_text(errors="replace").splitlines():
            m = re.match(r'\s*([A-Za-z_][A-Za-z0-9_]*)=(.*)', line)
            if m:
                env[m.group(1)] = m.group(2).strip().strip('"').strip("'")
        ip = ip or env.get("STATIC_IP", "")
        user = env.get("USER_NAME", user) or user
    return ip, user


def read_remote(ip, user):
    ssh = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=6", f"{user}@{ip}"]
    try:
        r = subprocess.run(ssh + ["bash -s"], input=REMOTE, capture_output=True,
                           text=True, timeout=45)
    except FileNotFoundError:
        die("找不到 ssh")
    except subprocess.TimeoutExpired:
        die(f"ssh {user}@{ip} 超时 —— 板子在线吗？")
    if r.returncode != 0:
        err = (r.stderr or "").strip()
        if "IDENTIFICATION HAS CHANGED" in err or "Host key verification failed" in err:
            print("⚠️⚠️ 板子的 ssh 主机密钥变了（重烧/OTA 会重新生成）—— 这是【要人来拍】的，", file=sys.stderr)
            print("    ⛔ 本脚本不替你改 known_hosts。确认无误后：", file=sys.stderr)
            print(f"      ssh-keygen -R {ip}", file=sys.stderr)
        die(f"ssh 失败（退出 {r.returncode}）：{err.splitlines()[-1] if err else '没有输出'}")
    return r.stdout


def parse(out):
    facts = {"kver": "", "release": {}, "scenario": [], "files": []}
    for line in out.splitlines():
        if line.startswith("KVER|"):
            facts["kver"] = line.split("|", 1)[1]
        elif line.startswith("R|"):
            m = re.match(r'([A-Za-z0-9_]+)="?(.*?)"?$', line[2:])
            if m:
                facts["release"][m.group(1)] = m.group(2)
        elif line.startswith("S|"):
            facts["scenario"].append(line[2:])
        elif "|" in line:
            p = line.split("|")
            if len(p) == 4 and p[0] in ("BIN", "LIB", "KO"):
                facts["files"].append({"group": p[0], "name": p[1], "sha": p[2], "size": p[3]})
    return facts


def local_sha12(path):
    import hashlib
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:12]


def main():
    ap = argparse.ArgumentParser(add_help=True)
    ap.add_argument("board", nargs="?", default=None, help="板子 IP（也可用 BOARD=）")
    ap.add_argument("--json", action="store_true", help="stdout 只出一个 JSON")
    ap.add_argument("--prebuilt", default=str(PREBUILT), help="拿什么当【我要的那一版】")
    a = ap.parse_args()

    say = (lambda *x: None) if a.json else (lambda *x: print(*x, file=sys.stderr))
    ip, user = resolve_board(a.board)
    if not ip:
        die("不知道板子地址：给 BOARD=<ip>（或写 runtime/cache/provision.env 的 STATIC_IP）")

    pre = Path(a.prebuilt)
    facts = parse(read_remote(ip, user))

    judged, hints, bad = [], [], 0
    for f in facts["files"]:
        lp = pre / f["name"]
        item = dict(f, local=None, verdict="")
        if not lp.is_file():
            # ⚠️ 不在 prebuilt 里的 = 不是"我要的那一版"那条路上的东西（脚本 / 别的来源）
            item["verdict"] = "不在 prebuilt 里（非本判据管的那一类）"
            hints.append(item)
            continue
        lsha = local_sha12(lp)
        item["local"] = lsha
        same = (lsha == f["sha"])
        item["verdict"] = "一致" if same else f"⛔ 板上 {f['sha']} ≠ 本地 {lsha}"
        if not same:
            bad += 1
        judged.append(item)

    # ⚠️ 提示：戳过期了多少（⛔ 不进退出码 —— 戳过期是**必然**的，不是错）
    stamp = facts["release"].get("BUILD_ID", "?")
    stale = []
    for k, v in facts["release"].items():
        if not k.startswith("BIN_"):
            continue
        m = re.match(r"([0-9a-f]{6,})\s", v)
        if not m:
            continue
        name = k[4:]
        live = next((f["sha"] for f in facts["files"] if f["name"] == name), None)
        if live and live != m.group(1):
            stale.append({"name": name, "stamp": m.group(1), "live": live})

    say(f"板子 {user}@{ip}（内核 {facts['kver']}）")
    say(f"  · 判据对象：{pre}")
    say(f"  · 板上场景（/etc/radxa-platform/scenario）：{facts['scenario'] or '（读不到）'}")
    say(f"  · 戳：SCENARIO={facts['release'].get('SCENARIO','?')} "
        f"BUILD_ID={stamp} BUILD_DATE={facts['release'].get('BUILD_DATE','?')}")
    say("")
    say(f"✅ 判据（来自 cache/prebuilt/ 的那几件）—— {len(judged)} 件，差 {bad} 件")
    for i in judged:
        say(f"     {i['name']:<20} {i['verdict']}")
    say(f"⚠️ 提示（不判错）：{len(hints)} 件不在 prebuilt 里"
        + ("（多半是脚本 / 别的来源）" if hints else ""))
    if stale:
        say(f"⚠️ 提示：**戳过期了 {len(stale)} 处** —— 戳是组镜像时写的，OTA 之后必然过期：")
        for s in stale:
            say(f"     {s['name']:<20} 戳里 {s['stamp']} · 实物 {s['live']}")
    else:
        say("⚠️ 提示：戳和实物没有出入（说明这张卡烧完之后没被 OTA 过 —— 或刚好一致）")

    if a.json:
        json.dump({"board": ip, "user": user, "kver": facts["kver"],
                   "scenario_on_board": facts["scenario"],
                   "stamp": {"SCENARIO": facts["release"].get("SCENARIO"),
                             "BUILD_ID": stamp,
                             "BUILD_DATE": facts["release"].get("BUILD_DATE")},
                   "judged": judged, "mismatch": bad,
                   "hints_not_in_prebuilt": [h["name"] for h in hints],
                   "stamp_stale": stale, "ok": bad == 0},
                  sys.stdout, ensure_ascii=False, indent=1)
        print(file=sys.stdout)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
