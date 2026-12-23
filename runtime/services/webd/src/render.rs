//! 渲染器：页面壳 + 工作 / 调试两种视图
//!
//! > 从 `main.rs` 拆出来的（2026-12-02）· ⭐ **行为一字未改**，只是搬家。
//! > ⚠️ 边界是文件里原有的 `// ── XXX ──` 分节（对照过行号，不是机械按行数）。

use crate::*;

// ── 渲染器 ──────────────────────────────────────────────────────
/// ⚠️ CSS 用 const + push_str 拼，**不用 format!** —— CSS 里 `{}` 太多，
///    走 format! 就得把每个大括号写成 `{{ }}`，改一次错一次。

/// ⭐ **Logo**：内联 SVG —— ⛔ **不引外部资源**（这个页面永远是"一个 HTML ✓"，
///    而且板子上不一定有网）。画的是一块**带引脚的板子**：一眼看出"这是硬件平台"。
pub(crate) const LOGO: &str = r##"<svg class="logo" viewBox="0 0 24 24" fill="none" aria-hidden="true"><rect x="5" y="5" width="14" height="14" rx="2.5" stroke="#3ddc84" stroke-width="1.6"/><rect x="9.5" y="9.5" width="5" height="5" rx="1" fill="#3ddc84" opacity=".85"/><g stroke="#98a2b3" stroke-width="1.3" stroke-linecap="round"><path d="M9 2.6v2M12 2.6v2M15 2.6v2M9 19.4v2M12 19.4v2M15 19.4v2M2.6 9h2M2.6 12h2M2.6 15h2M19.4 9h2M19.4 12h2M19.4 15h2"/></g></svg>"##;

pub(crate) const CSS: &str = r#"
:root{color-scheme:dark;
 --plane:#0a0c10;--surface:#161a21;--ink:#eef1f5;--ink2:#98a2b3;
 --border:rgba(255,255,255,.10);
 --good:#3ddc84;--warning:#fbb315;--serious:#f18a59;--critical:#ef4b4b;}
*{box-sizing:border-box}
body{margin:0;color:var(--ink);
 /* ⭐ 背景不再是一块死黑：两团很淡的光晕，看得出"这是块板子的控制台" */
 background:
   radial-gradient(1100px 520px at 12% -12%, #16202e 0%, transparent 62%),
   radial-gradient(900px 460px at 92% -6%, #1d1a2c 0%, transparent 58%),
   var(--plane);
 background-attachment:fixed;
 font:13px/1.45 system-ui,-apple-system,"Segoe UI","Noto Sans CJK SC",sans-serif;}
.wrap{max-width:1180px;margin:0 auto;padding:14px 14px 34px}
/* ⭐ 品牌区：Logo + 主名（**主名是这个平台**，不是某块板子） */
header{display:flex;align-items:center;gap:12px;margin-bottom:14px;flex-wrap:wrap}
.brand{display:flex;align-items:center;gap:9px}
.logo{width:24px;height:24px;flex:none;display:block}
h1{font-size:15px;margin:0;font-weight:650;letter-spacing:.2px}
/* ⭐ 副标题 = **硬件主控**（以后会有更多块）—— ⭐ 指示灯标出**当前正在跑的那块** */
.boards{display:flex;align-items:center;gap:12px;flex-wrap:wrap}
.boards .b{display:flex;align-items:center;gap:6px;color:var(--ink2);font-size:11.5px}
.boards .b.on{color:var(--ink)}
.live{width:7px;height:7px;border-radius:50%;background:#4a5568;flex:none}
.live.on{background:var(--good);box-shadow:0 0 7px var(--good)}
.sub{color:var(--ink2);font-size:11px}
.spacer{flex:1}
/* ⭐ 传输层那一排（`/ws-test`）—— 形状同调试子菜单：**选中的那条亮着** */
.links a.lk{display:inline-block;margin-right:4px;padding:3px 9px;font-size:11.5px;
 border:1px solid var(--border);border-radius:7px;background:var(--surface);
 color:var(--ink2);text-decoration:none}
.links a.lk:hover{border-color:#519ced}
.links a.lk.on{color:var(--ink);border-color:#519ced}
/* ⭐⭐ **左菜单 + 右内容**（2026-12-05 改的布局，见 [界面统一-方案]）
   ⚠️ 菜单在**刷新区 `#live` 外面**：自动刷新永远不碰它 ⇒ 选中态稳、不会闪 ✓
   （这是"导航常驻"那条通用做法，不是照抄哪个产品） */
.cols{display:flex;gap:16px;align-items:flex-start}
.side{flex:0 0 150px;display:flex;flex-direction:column;gap:3px;position:sticky;top:12px}
.side a{padding:7px 11px;font-size:12.5px;color:var(--ink2);text-decoration:none;
 border-radius:8px;border:1px solid transparent}
.side a:hover{background:var(--surface);color:var(--ink)}
/* ⚠️ 选中态是**实色块** —— 🧪 原来（页签那一版）只换一档背景色，用户说"完全看不出来" */
.side a.on{background:#519ced;color:#0a0c10;font-weight:650}
.side a.ext{border-color:var(--border)}          /* 外链：画个框，看得出"这是另一台东西" */
.side .sect{font-size:10.5px;color:var(--ink2);opacity:.7;padding:9px 11px 1px}
.content{flex:1;min-width:0}
/* 窄屏（手机看）就堆成一列 —— ⛔ 不硬撑两栏 */
@media (max-width:720px){
  .cols{flex-direction:column}
  .side{flex-direction:row;flex-wrap:wrap;position:static;flex:1 1 auto}
}
.rate{color:var(--ink2);font-size:11px}
.rate select{background:var(--surface);color:var(--ink);border:1px solid var(--border);
 border-radius:6px;padding:3px 5px;font-size:11px;font-family:inherit}
/* 状态：色 + 图标 + 文字（⚠️ **好状态那个字不印出来** —— 见 `state_word`）。
   `.wstate` 那一列**留着宽度**：坏状态的字一出现，位置才不跳。 */
.dot{display:inline-flex;justify-content:center;width:13px;font-size:12px}
.good{color:var(--good)}.warning{color:var(--warning)}
.serious{color:var(--serious)}.critical{color:var(--critical)}
.muted{color:var(--ink2)}.busy{color:var(--warning)}
/* 工作模式：一屏，每模块一行 */
.work{border:1px solid var(--border);border-radius:10px;background:var(--surface);overflow:hidden}
.wrow{display:grid;grid-template-columns:16px 170px 56px 46px 1fr;align-items:center;
 gap:8px;padding:7px 12px;border-top:1px solid var(--border);font-size:12px}
.wrow:first-child{border-top:0}
.wname{font-weight:600}
.wbus{color:var(--ink2);font-size:10px}
.wstate{font-size:11px}
.wval{text-align:right;font-variant-numeric:tabular-nums}
/* ── 调试模式的子菜单 ──
   ⭐ 每组带一个状态点（+ 出问题时那个词）：**只看得到选中那组时，
      别组的问题必须还能看见**，否则"更清晰"就变成了"看不见"。 */
.subtabs{display:flex;flex-wrap:wrap;gap:6px;margin-bottom:9px}
.subtabs a{display:inline-flex;align-items:center;gap:6px;padding:5px 11px;
 border:1px solid var(--border);border-radius:8px;background:var(--surface);
 color:var(--ink2);text-decoration:none;font-size:11.5px}
.subtabs a:hover{border-color:#519ced}
.subtabs a.on{color:var(--ink);border-color:#519ced}
.subtabs .sstate{font-size:10px;opacity:.85}
.subtabs a.on .sstate{opacity:1}
/* 调试模式：卡片 */
/* ⚠️ align-items:start 是必须的：不然同一行的卡片会被拉到一样高，
   于是短卡（SoC）下面空一大块、长卡（ToF）把整行撑高 —— 白扔屏幕。 */
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(340px,1fr));gap:8px;
 align-items:start}
.card .live iframe{width:100%;aspect-ratio:16/9;border:1px solid var(--border);border-radius:8px;background:#000;display:block}
.card{background:var(--surface);border:1px solid var(--border);border-radius:10px;padding:10px 12px}
.chead{display:flex;align-items:center;gap:6px;margin-bottom:8px}
.chead b{font-size:12px}
.chip{font-size:10px;color:var(--ink2);border:1px solid var(--border);border-radius:5px;padding:1px 5px}
.cstate{font-size:10px;margin-left:auto}
.rows{display:grid;gap:3px}
/* ⭐⭐ 卡内两段（[D-060] 第 2 步）：【现在】跟着卡的快档刷 · 【判断 · 账】走慢档 ✓
   ⚠️ 那一道横线是**有意的** —— 让"这两类东西本来就不是一回事"一眼看得见，
   而不是让人自己猜"为什么有的行 1 秒动、有的要 5 秒才动" ✓ */
.chk{margin-top:8px;padding-top:7px;border-top:1px solid var(--border)}
.chkcap{font-size:10px;color:var(--ink2);margin:0 0 4px}
.row{display:flex;gap:6px;font-size:11.5px;align-items:baseline}
.k{color:var(--ink2);min-width:84px;flex:none}
.v{font-variant-numeric:tabular-nums;display:flex;align-items:baseline;gap:5px;flex-wrap:wrap}
.hint{color:var(--ink2);font-size:10.5px}
.acts{display:flex;flex-wrap:wrap;gap:6px;margin-top:9px}
.btn{display:inline-block;padding:5px 10px;border-radius:7px;border:1px solid var(--border);
 background:var(--plane);color:var(--ink);text-decoration:none;font-size:11.5px}
.btn:hover{border-color:#519ced}
.btn.off{color:var(--ink2);border-style:dashed}
.cnote{margin:8px 0 0;color:var(--ink2);font-size:10.5px;line-height:1.4}
/* ToF 热图：单色顺序梯度（近亮远暗），无效格不靠颜色 */
.tof-grid{display:grid;grid-template-columns:repeat(8,1fr);gap:2px;background:var(--plane);
 border:1px solid var(--border);border-radius:8px;padding:2px;max-width:296px;margin:9px 0 4px}
.cell{aspect-ratio:1;display:flex;align-items:center;justify-content:center;
 font-size:10px;font-variant-numeric:tabular-nums;border-radius:3px}
.cell.none{background:#232323;color:var(--ink2)}
.meter{height:10px;background:var(--plane);border:1px solid var(--border);border-radius:5px;
 overflow:hidden;max-width:296px;margin:8px 0 2px}
.meter i{display:block;height:100%;background:#519ced}
/* 摄像头那一帧：灰度图，宽度撑满卡片、不拉变形 */
.cam{display:block;width:100%;max-width:296px;height:auto;margin:9px 0 2px;
 border:1px solid var(--border);border-radius:8px;background:var(--plane)}
details{margin-top:12px;border:1px solid var(--border);border-radius:10px;background:var(--surface)}
/* ⭐ 日志那条 `pre.log`（日志页那块）—— **必须有滚动框**：
   ⚠️ 原来**一条 `pre` 规则都没有** ⇒ 200 行把整页撑得老长，还不能滚
   （而调试页那个折叠块有 `details pre{max-height:50vh;overflow:auto}` —— 两边不一致）
   🧪 2026-12-05 用户："会超出页面布局，没有像 trace-view 那样可以左右上下拖动" */
pre.log{margin:0;max-height:60vh;overflow:auto;white-space:pre;font-size:11px;line-height:1.5}
/* ⭐ 嵌进来的时序面板（`/trace`）—— 给它一块够大的地方，别让它缩成一条缝 */
iframe.embed{width:100%;height:74vh;border:1px solid var(--border);border-radius:10px;background:var(--plane)}
summary{cursor:pointer;padding:8px 12px;font-size:11px;color:var(--ink2)}
details pre{margin:0;padding:0 12px 12px;max-height:50vh;overflow:auto;font-size:11px;
 line-height:1.5;white-space:pre-wrap;word-break:break-all;
 font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace}
footer{color:var(--ink2);font-size:10.5px;margin-top:12px}
footer a{color:var(--ink2)}
"#;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Work,
    Debug,
    /// ⭐ **日志页**（`/log`）—— 和工具页相反：它**要**自刷新（看日志就是要看它动）。
    ///    `#live` 的 api 指到 `/api/log` ✓
    ///
    /// 🧪 2026-12-04：用户说「网页日志好像没有了」——
    ///    块其实**还在**（`/debug` 上那个折叠块 ✓），但**没有任何入口指向它** ✗
    ///    （`/log` 那条路由**没人链接**）→ 等于看不见 ✓
    Log,
    /// ⭐ **工具页**（`/ws-test` 链路测试）：**不自刷新**（`api` 是空串）+ 菜单高亮「链路」。
    ///
    /// ⚠️⚠️ **工具页必须有这么一个"不自刷新"的模式**，不能借 `Debug`：
    ///    借了的话 `#live` 会带着 `data-api="/api/debug"`，
    ///    于是 **JS 每 N 秒把整块内容换掉** —— 工具页里的**按钮和日志会全没**。
    ///    🧪 2026-12-03 真写错过（`/ws-test` 第一版就是借的 Debug）。
    ///    🔁 同 [08-界面与面板] 那条规矩：**动作/工具不能挂在自刷新的页上**。
    ///    表现：`#live` 不带 `data-api`，而 JS 那边**没有 data-api 就不起定时器**。
    Link,
    /// ⭐ **时序面板**（`/trace`）—— **把宿主机上那个面板嵌进来**（iframe）。
    ///    ⚠️ 面板本身**跑在你电脑上**（要写你电脑的盘、调你的 VS Code），⛔ 不在板子上；
    ///    这里只是**给它一个位子**（用户 2026-12-06："不能直接嵌入在当前网页内吗？像日志一样"）。
    ///    ⛔ 不自刷新：里面是个活页面，刷它等于每 5 秒重载那个面板 ✗
    Trace,
}

/// ⭐⭐ **左边那个菜单**：`(菜单要的 key, 显示名, 链接)` —— 加一项就在这儿加一行。
/// ⚠️ 每一项都是**真链接**（可收藏、可前进后退、没 JS 也能用）——
///    ⛔ 不用前端框架，也不需要 JS 路由（webd 的零依赖原则）。
const MENU: &[(&str, &str, &str)] = &[
    ("work", "总览", "/"),
    ("debug", "调试", "/debug"),
    ("log", "日志", "/log"),
    ("link", "链路", "/ws-test"),
    ("trace", "时序", "/trace"),
];

/// 页面上那段 JS。
///
/// ⭐⭐ **为什么不再用整页刷新（`<meta refresh>`）**：
///    ① 整页刷新会**打断阅读、丢滚动位置**，日志还会跳；
///    ② 更讨厌的是 —— **点一个按钮（比如"录音"）跳走再回来，页面就回到初始态**
///       （用户的原话："我点某个按钮，一刷新就会回到初始态"）。
///    → 所以改成：**局部换内容**（`innerHTML` 换掉那一块），页面不动。
///      ⭐ 而且按钮也走 fetch 触发，**不跳页**，所以模式和滚动位置都留着。
///
/// ⚠️ 它是**原生 JS、无依赖**（同 webd 的零依赖原则）：只用 fetch + innerHTML。
///    没有 JS 时页面**仍然是完整的**（服务端渲染好的），只是不会自动更新 ——
///    按钮还是普通链接，照常能用。
pub(crate) const JS: &str = r#"
(function () {
  var el = document.getElementById('live');
  var api = el.dataset.api;            // 当前模式对应的片段接口
  var timer = null;
  var last = {};                       // 每【段】上次刷的时刻（键 = "<卡>|<段>"）

  // ⭐⭐ [D-060] 那一档选择器：`auto`（默认 = **各段按自己的档** ✓）·
  //    给个秒数（**两段都按它** —— "覆盖"的意思就是"别管自动分档了" ✓）· `0`（停）
  //    ⚠️ ⛔ 只认这五个值：localStorage 里留了个别的（比如 `7`）一律**当 auto** ✓
  //       （🔁 2026-12-22 顺手修了一处**下拉会撒谎**的真 bug：它以前拿"默认秒数"去填
  //         ⇒ 明明开着 `auto`、下拉却显示"全部 5 秒" ✗ —— 见下面 `sel.value = mode()`）
  var RATES = ['auto', '1', '5', '30', '0'];
  function mode() {
    var m = localStorage.getItem('webd.rate');
    return (m && RATES.indexOf(m) >= 0) ? m : 'auto';
  }
  // ⭐ **这一段该多久刷一次**：`auto` ⇒ 读 **DOM 上那一个数**（⛔ 不在 JS 里再抄一份档位表 ✓）
  function segSecs(secs, m) {
    if (m === '0') return 0;
    return (m === 'auto') ? +(secs || 0) : +m;
  }
  // ⭐ 默认值由服务端注入（WEB_DEFAULT_RATE）—— 一个数只有一处定义，
  //    不会出现"服务端以为是 5 秒、JS 里写死 3 秒"这种对不上。
  // ⚠️ 那个 `WEB_DEFAULT_RATE`（服务端注入）现在只当"不是卡片那一档"（总览/日志）的默认节拍 ✓
  function rate() {
    var d = window.WEB_DEFAULT_RATE || 5;
    var m = mode();
    return (m === 'auto') ? d : +m;
  }

  function tick() {
    var nodes = el.querySelectorAll('.card[data-key]'), i;
    if (nodes.length) {
      var m = mode();
      for (i = 0; i < nodes.length; i++) {
        var node = nodes[i], k = node.dataset.key;
        // ⭐【现在】那一段：档从卡上读（`data-cad` ✓）
        if (due(k + '|now', segSecs(node.dataset.cad, m))) seg(node, 'now', k);
        // ⭐⭐【判断 · 账】那一段（[D-060] 第 2 步）：**只在真有这一段时**才起第二个计时器 ✓
        //    ⛔ 没有这一段就不请求（空段白发一次 ✗）· 秒数同样从 DOM 上读（`data-chk` ✓）
        if (node.querySelector('[data-region="chk"]')
            && due(k + '|chk', segSecs(node.dataset.chk, m))) seg(node, 'chk', k);
      }
      return;
    }
    // ⚠️ 不是卡片那一档（总览 / 日志）⇒ 整块刷（老规矩 ✓）
    //    ⭐⭐ [D-063] **得有一道闸** —— 这一档用**服务端注入的那个默认节拍**（`rate()` ✓）。
    //    🧪 上一版（[D-060] 第 1 步重写这段时）**把这闸丢了** ✗ ⇒ 于是 `tick`（**每 250 ms 一醒**）
    //       每次都拉整块（`/api/log` = 每秒 4 次 `journalctl` ✗），而且**下拉连"停"都对它无效**
    //       （⚠️ 那时 `rate()` 只剩"填下拉"那一处用法 ⇒ 而它填的还是默认值 ⇒ 下拉还撒谎 ✗）
    //    ⚠️ 这条**只在代码上判的**（HEAD 的 `tick` 里那一段**确实没有**任何节拍判断 ✓）——
    //       ⛔ **没在浏览器里量到**：`/` 和 `/log` 这两页会把无头 Chrome 的**虚拟时间冻住**
    //       （🧪 摘掉这道闸再跑**一样冻** ⇒ 是**工装的边界**，不是这道闸弄的 ✓ 见 tools/verify-two-regions.sh）
    //    ⚠️ 那时候 `rate()` 还成了**死代码**（只剩"填下拉"那一处 ⇒ 而它填的又是默认值 ⇒ 下拉撒谎 ✗）
    var api = el.dataset.api;            // ⚠️ **每次现读** —— 切了子菜单之后 api 会变 ✓
    if (!api) return;
    if (!due('|block', rate())) return;   // ⭐ 到点了才拉（"停" ⇒ rate() 是 0 ⇒ due 回 false ✓）
    fetch(api, { cache: 'no-store' })
      .then(function (r) { return r.ok ? r.text() : null; })
      .then(function (t) { if (t !== null) swap(t); })
      .catch(function () {});
  }

  // ⭐⭐ **换内容之前先把"有状态的 DOM"记下来，换完再放回去**（2026-12-05 加）
  //    ⚠️ 不记的话，`innerHTML = t` 会把**滚动位置**和 **`<details>` 的开合**一起冲掉：
  //       🧪 用户报的"调试界面仍然会有一闪而过的日志"、"日志滚着滚着回顶"都是它。
  //    ⭐ 按下标对（前后结构一样）—— 这正是 D-030 那条"`#live` 里装什么、api 就回什么"
  //       保证的；形状一旦对不上，这里就只是"尽力而为"，不会报错。
  function snap(host) {
    var s = [], n = (host || el).querySelectorAll('*'), i;
    for (i = 0; i < n.length; i++) {
      s.push([n[i].scrollTop || 0, n[i].scrollLeft || 0, n[i].open ? 1 : 0,
              n[i].tagName === 'DETAILS' ? 1 : 0]);
    }
    return s;
  }
  function fix(s, host) {
    if (!s) return;
    var n = (host || el).querySelectorAll('*'), i;
    for (i = 0; i < n.length && i < s.length; i++) {
      if (s[i][0]) n[i].scrollTop = s[i][0];
      if (s[i][1]) n[i].scrollLeft = s[i][1];
      if (s[i][3]) n[i].open = !!s[i][2];   // ⚠️ 只对 `<details>` 动 `open`
    }
  }
  function swap(t) {
    var s = snap(el);
    el.innerHTML = t;
    fix(s, el);
  }

  // ⭐⭐ [D-060] **每张卡各自一个节拍**（第 2 步之后：每张卡**最多两段**）：
  //    只换【到点的那一段】—— 别的卡、以及同一张卡的另一段，一个字节都不用重传 ✓
  //    · 秒数从 DOM 上读（`data-cad` / `data-chk` ✓；0 = 不刷）—— ⛔ 不在 JS 里再抄一份档位表 ✗
  //    · 这一档**不是卡片**（总览/日志那种整块）⇒ 走老规矩：整块刷 ✓
  //  ⚠️ "到点了没"按 **<卡>|<段>** 各记一份 ⇒ 两个计时器不会互相顶掉 ✓
  function due(slot, secs) {
    var now = Date.now();
    if (secs <= 0) return false;
    if (last[slot] && now - last[slot] < secs * 1000) return false;
    last[slot] = now;
    return true;
  }
  function seg(node, part, key) {
    var box = node.querySelector('[data-region="' + part + '"]');
    if (!box) return;                    // ⛔ 没有这一段就不请求（空段白发一次 ✗）
    var q = (part === 'chk') ? 'part=chk' : '';
    // ⚠️ 把**页面带来的查询串**接着传下去（`?token=…`）—— 子资源请求**不带页面凭据** ✓
    //    🔁 这里原来写的是 `loc.search` —— `loc` **从来没定义过** ⇒ 每次刷一张卡都抛
    //       ReferenceError ⇒ **卡根本刷不动**（✗ 而且它不报在页面上，只在控制台里 ✓）
    //       2026-12-22 改成 `location.search`，并且顺手把 `part=chk` 和它**合起来拼** ✓
    var p = location.search.replace(/^\?/, '');
    var url = '/api/card/' + encodeURIComponent(key)
            + ((q || p) ? '?' + ((q && p) ? q + '&' + p : q + p) : '');
    fetch(url, { cache: 'no-store' })
      .then(function (r) { return r.ok ? r.text() : null; })
      .then(function (t) {
        if (t === null) return;
        // ⭐⭐ 只换【这一段】 —— ⛔ **永不碰【live】**（那里面嵌着流 / 以后放波形 ✓
        //    换一次就等于把流重开一次 ✗）；卡本身（section）也不换 ⇒ 引用一直有效 ✓
        var s = snap(box);
        box.innerHTML = t;
        fix(s, box);
      })
      .catch(function () { /* 断线：这一拍不更新，下一拍再来 ✓ */ });
  }
  function schedule() {
    if (timer) clearInterval(timer);
    last = {};
    // ⚠️ 250 ms 一醒：只做"谁到点了"的判断（不请求 ✓）⇒ 便宜的哨兵
    timer = setInterval(tick, 250);
  }

  window.setRate = function (v) {
    if (RATES.indexOf(v) < 0) return;    // ⛔ 只收认得的档（别让一个野值进 localStorage）
    localStorage.setItem('webd.rate', v);
    schedule();
  };

  // ⭐ 动作按钮：fetch 触发 + 立刻刷一次，**不跳页**（跳页 = 回到初始态）
  window.act = function (a) {
    // ⭐ 动作类按钮按下去 ⇒ **立刻刷它所在的那张卡**（⛔ 不等节拍：抓一帧/起租约都得当场看见 ✓）
    //    ⭐⭐ 而且**两段都刷**：一个动作会同时改【现在】和【判断 · 账】——
    //       只刷一段的话，另一段要等到它自己的节拍（最多 5 秒）才跟上 ✓（"按了没反应"的形状）
    var card = a.closest ? a.closest('.card[data-key]') : null;
    fetch(a.getAttribute('href'), { cache: 'no-store' })
      .then(function () {
        setTimeout(function () {
          if (card) {
            var k = card.dataset.key;
            delete last[k + '|now'];     // 把这一段的表拨回零 ⇒ 下一拍就刷（两段都拨 ✓）
            delete last[k + '|chk'];
            tick();
          } else { setTimeout(tick, 400); }
        }, 400);
      });
    return false;
  };

  // ⭐ 调试模式的子菜单：切过去就只刷那一组。
  //    链接本身是 `href="/debug?g=…"` —— **没 JS 时它就是普通跳转**（照样能用）。
  window.tab = function (a) {
    var api = a.getAttribute('data-api');
    fetch(api, { cache: 'no-store' })
      .then(function (r) { return r.ok ? r.text() : null; })
      .then(function (t) {
        if (t !== null) {
          swap(t);
          el.dataset.api = api;      // ⭐ 之后每拍只刷这一组
        }
      });
    return false;
  };

  // ⭐⭐ **没有 `data-api` = 这一页不自刷新**（工具页，比如 `/ws-test`）。
  //    ⚠️ 必须**显式判**：不判的话每 N 秒白打一个 404（`fetch(undefined)`），
  //       而且一旦哪天"空 api"变成了别的行为，就会**把工具页自己的内容冲掉**。
  if (el.dataset.api) {
    // ⭐ 下拉**显示当前真的那一档** —— ⚠️ 原来填的是"默认秒数"⇒ 开着 `auto`
    //    却显示"全部 5 秒"（**控件撒谎** ✗）。`mode()` 认不出来就回 `auto` ✓
    var sel = document.getElementById('rate');
    if (sel) sel.value = mode();
    schedule();
    // 先等页面画完再开始轮询，避免一上来就抢带宽
    window.addEventListener('load', function () { setTimeout(tick, 200); });
  }
})();
"#;

/// ⭐ `extra` 是**刷新区之外**（`#live` 后面）那一块 —— 给"不该被自动刷新动到"的东西用。
///
/// ⚠️⚠️ 为什么要有这个槽（🧪 2026-12-05 用户报"调试界面仍然会有一闪而过的日志"）：
///   调试页原来把日志块 + 两个链接**拼在 `inner` 里**（= 塞进 `#live`），
///   而 `/api/debug` 回的是 `render_debug_cards()` —— **不含**日志块
///   ⇒ 页面加载后第一次轮询（5 秒）**就把日志块整个抹掉**（不是"闪"，是**没了**）。
///   ⇒ 要么让 api 也回日志（每 5 秒白传 200 行 ✗ 那是当初特意避开的），
///     要么**把它放到刷新区外面** ← 选了这条（日志本来也不需要自己刷）。
///   🔁 同 [D-030](../../../cmemory/10-决策日志.md)：**`#live` 里装什么，那个 api 就回什么**；
///      ⚠️ 这条路径原来写少了一级（`../../cmemory` ⇒ 解析成 `services/cmemory` ✗ 不存在）——
///      🧪 2026-12-16 把判据的扫描面放宽到【代码注释】之后，它当场被翻出来 ✓
///      而"有状态的 DOM"（折叠块、滚动位置）**最好根本不在刷新区里**。
pub(crate) fn page_shell(mode: Mode, inner: &str, extra: &str) -> String {
    let host = html_escape(&read_trim("/etc/hostname"));
    let kern = html_escape(&read_trim("/proc/sys/kernel/osrelease"));
    // ⭐ **副标题 = 硬件主控**。名字**从卡里读**（`/etc/radxa-platform-release` 的 `NAME`，
    //    值来自 board/machine.conf 的 `machine.name`）—— ⛔ 不再写死板名（[D-049]）：
    //    🧪 原先这里是 `BOARDS` 常量写死的 `"Radxa Zero 3w"` ⇒ 消费者装上去，页面上写着**别人的板名** ✗
    //    指示灯标出**当前正在跑的这一块** ✓（"当前用的是它"，而不是再写一句"正常"）
    //    ⚠️ 读不到那个名字 ⇒ 那一行**不出现**（⛔ 不编一个名字出来 —— 同 card_version 那条 ✓）
    let boards: String = match card_name() {
        Some(n) => format!(
            "<span class=\"b on\"><span class=\"live on\"></span>{}</span>",
            html_escape(&n)
        ),
        None => String::new(),
    };
    // ⚠️ `Static`/`Link` 的 api 是**空串** —— 下面会**整个省掉 `data-api` 属性**
    //    （不能写成 `data-api=""`：那是个"有值但为空"的属性，JS 那边判不出来）。
    let (nav, api) = match mode {
        Mode::Work => ("work", "/api/work"),
        Mode::Debug => ("debug", "/api/debug"),
        Mode::Log => ("log", "/api/log"), // ⭐ 日志页：自己刷自己
        Mode::Link => ("link", ""),       // 链路工具页：不自刷新，菜单高亮"链路"
        Mode::Trace => ("trace", ""),     // 时序面板：不自刷新（里面是活的 iframe）
    };
    let api_attr = if api.is_empty() {
        String::new()
    } else {
        format!(" data-api=\"{api}\"")
    };
    let mut h = String::with_capacity(8192 + inner.len());
    h.push_str("<!doctype html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\">\n");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n");
    // ⚠️ 这里【故意没有】meta refresh —— 整页刷新已经换掉了，见 JS 那段注释
    // ⭐ 标签页/收藏夹那一栏也换成**平台名**（那是"这个网页叫什么"最显眼的一处）——
    //    ⚠️ 后面仍跟着 hostname：**多块板子各开一个标签时，得能分得清谁是谁**。
    h.push_str(&format!(
        "<title>Linux Develop Platform · {host}</title>\n\
         <style>{CSS}</style></head><body><div class=\"wrap\">\n"
    ));
    // ⚠️ "刷新"那个下拉在**不自刷新的页上要藏掉** —— 一个点了没用的控件比没有更糟
    //    （和 `08-界面与面板` 那条同源：**忙时按钮变灰，不隐藏；但一个永远无效的控件不该在**）。
    let rate_ctl = if api.is_empty() {
        String::new()
    } else {
        // ⭐⭐ [D-060] 选择器 = **覆盖**（⛔ 不是默认）：
        //    · `auto`（**默认**）⇒ 每张卡按**它自己声明的档**（实时 ~1 s · ~2 s · 状态 ~5 s ✓）
        //    · 给个秒数 ⇒ **全部**按那个数刷（"我就想全快/全慢" ✓）
        //    · `0` ⇒ **停**（⭐ 有用的：看日志/读页面时不想它动 ✓）
        "<label class=\"rate\">刷新 <select id=\"rate\" onchange=\"setRate(this.value)\">\
           <option value=\"auto\">按各卡自己的节拍</option>\
           <option value=\"1\">全部 1 秒</option><option value=\"5\">全部 5 秒</option>\
           <option value=\"30\">全部 30 秒</option><option value=\"0\">停</option>\
         </select></label>"
            .to_string()
    };
    // ⭐ **左边的菜单**（常驻、在 `#live` 外面 —— 自动刷新永远不碰它）
    let mut side = String::new();
    for (key, label, href) in MENU {
        side.push_str(&format!(
            "<a class=\"{on}\" href=\"{href}\">{label}</a>",
            on = if *key == nav { "on" } else { "" }
        ));
    }
    h.push_str(&format!(
        "<header>\
           <span class=\"brand\">{LOGO}<h1>Linux Develop Platform</h1></span>\
           <span class=\"boards\">{boards}</span>\
           <span class=\"sub\">{kern}</span>\
           <span class=\"spacer\"></span>{rate_ctl}\
         </header>\n\
         <div class=\"cols\">\n<nav class=\"side\">{side}</nav>\n<div class=\"content\">\n"
    ));
    // ⭐ 只有这一块会被换掉 —— 头、尾、模式、滚动位置都不动
    //    （`Static`/`Link` 下连 `data-api` 都没有 → 这一块**谁都不动它**）
    h.push_str(&format!("<div id=\"live\"{api_attr}>\n{inner}\n</div>\n"));
    // ⭐ 刷新区**之外**那一块（见函数头的 `extra` 说明）—— 自动刷新永远不碰它
    h.push_str(extra);
    // 关掉 `content` / `cols` 两个盒子（和上面那两行配对）
    h.push_str("</div>\n</div>\n");
    // ⭐ 页脚带上**这张卡的版本** —— "手里这张是哪次构建"必须能一眼看到。
    //    🧪 已经吃过一次亏：烧出来的卡少两个服务，**老卡上完全看不出来**。
    let ver = card_version()
        .map(|v| format!(" · 版本 {v}"))
        .unwrap_or_default();
    h.push_str(&format!(
        "<footer>局域网明文（Basic 认证）· 别暴露到公网{ver}\
         <noscript> · ⚠️ 没开 JS：页面不会自动更新，手动刷新即可</noscript></footer>\n"
    ));
    h.push_str(&format!(
        "<script>window.WEB_DEFAULT_RATE={REFRESH_SECS};</script>\n<script>{JS}</script>\n"
    ));
    h.push_str("</div></body></html>");
    h
}

/// ⭐ **状态词的呈现** —— **好状态不写字**。
///
/// 用户 2026-12-04：*"有了指示灯，就不要有正常这样的字样，避免重复，要保持页面精简"*。
///    → 好状态是"**没什么可报的**"：指示灯（图标 + 颜色）本身就是那个字 ✓
/// ⚠️ **但坏状态照写** —— 那会儿字是**信息**（"注意/异常/故障"是三件不同的事），
///    不是重复；而且**字一出现本身就是警报**（一整列干净的行里冒出一个红字，
///    眼睛自己会停在那儿 —— 这比每行都印个字更好用）。
/// ⛔ **词一个字都没丢：始终进 `title=`** —— 悬停看得到、屏幕阅读器读得到 ✓
///    （三重编码里"文字"那一重从"印在脸上"改成"随叫随到"）
/// ⭐ **形状那一重只剩两种**（同一天用户定的，见 `core::State::icon`）：
///    **实心圆 `●` = 有状态（好坏看颜色）· 空心圆 `○` = 未接入**。
///    ⚠️ ⇒ **"注意 / 异常 / 故障"在色盲和打印下分不开**（只有颜色不同）——
///       这不是新引进的（原来 `注意`/`异常` 都是 `▲`，本来就分不开），
///       而是**明确接受**它，换来"一眼看得出是好是坏"。**别当成 bug 去"修"。**
fn state_word(st: State) -> (String, &'static str) {
    let w = st.text();
    let shown = if st == State::Good { "" } else { w };
    (format!(" title=\"{w}\""), shown)
}

/// **工作模式**：每模块一行，一屏看完 —— 只回答"这台机器现在正不正常"。
pub(crate) fn render_work() -> String {
    page_shell(Mode::Work, &render_work_rows(), "")
}

/// 工作模式那几行的**片段**（局部刷新换的就是这一块）。
pub(crate) fn render_work_rows() -> String {
    let panels = build_panels();
    let mut rows = String::new();
    for p in &panels {
        let (s_title, s_word) = state_word(p.state);
        rows.push_str(&format!(
            "<div class=\"wrow\">\
               <span class=\"dot {cls}\">{ic}</span>\
               <span class=\"wname\">{title}</span>\
               <span class=\"wbus\">{bus}</span>\
               <span class=\"wstate {cls}\"{s_title}>{s_word}</span>\
               <span class=\"wval\">{val}</span>\
             </div>",
            cls = p.state.cls(),
            ic = p.state.icon(),
            title = html_escape(&p.title),
            bus = p.bus,
            val = html_escape(&p.summary),
        ));
    }
    format!("<div class=\"work\">\n{rows}</div>")
}



/// 子菜单标签栏（每组带一个状态点 + 文字）。
///
/// ⭐ **总线号是在这儿【拼】出来的，不是写在 `core` 里的常量。**
///    🧪 原来 `core::panel::Group::title()` 返回 `HAT（i2c-2 / i2c-3）` ——
///    那是**板级事实住在 core 里**，被 `tools/check-layers.sh` 抓了。
///    ⭐ 现在 core 只给抽象名（`HAT` / `总线`），具体是哪条总线**从面板数据里取**
///    （每块面板本来就带 `bus=`）—— 「事实由数据带，不由常量带」。
pub(crate) fn render_subtabs(panels: &[Panel], cur: Group) -> String {
    let mut s = String::from("<nav class=\"subtabs\">");
    for g in Group::ALL {
        let st = group_state(panels, g);
        let on = if g == cur { " class=\"on\"" } else { "" };
        let (s_title, s_word) = state_word(st);
        // 这一组下面出现过哪些总线（去重、保持出现顺序）
        let mut buses: Vec<&str> = Vec::new();
        for p in panels.iter().filter(|p| p.group == g) {
            if !p.bus.is_empty() && !buses.contains(&p.bus.as_str()) {
                buses.push(p.bus.as_str());
            }
        }
        let title = if buses.is_empty() {
            g.title().to_string()
        } else {
            format!("{}（{}）", g.title(), buses.join(" / "))
        };
        s.push_str(&format!(
            "<a{on} href=\"/debug?g={key}\" data-api=\"/api/debug?g={key}\" onclick=\"return tab(this)\">\
             <span class=\"dot {cls}\">{ic}</span>{title}\
             <span class=\"sstate {cls}\"{s_title}>{s_word}</span></a>",
            key = g.key(),
            cls = st.cls(),
            ic = st.icon(),
            title = title,
        ));
    }
    s.push_str("</nav>");
    s
}

/// **调试模式**：卡片 + 原始值 + 判据 + 动作 —— 独立测任何一个模块。
/// `g` 是当前选中的子菜单：**只渲染那一组**（也意味着别组的数据不刷新）。
pub(crate) fn render_debug(g: Group) -> String {
    // ⚠️ 这里原来印的是 `/var/log/syslog` —— **路径改名（内存那份）之后漏改的**：
    //    2026-12-04 起活的那份在 `/run/log/syslog`（默认不写 SD，见 `machine.conf`）。
    //    ⭐ 用常量 `SYSLOG` 拼，**别手抄路径** —— 抄一次就有一处会过期。
    let (log_ls, log_src) = log_lines("", "");
    let log = format!(
        "<details><summary>日志 · {} 最后 {LOG_LINES} 行（点开；⛔ 这一块**不跟着自动刷新**）\
         </summary>{}</details>",
        log_src.label(),
        log_pre(&log_ls)
    );
    // ⚠️ 日志**不参与自动刷新**（200 行每一次都传一遍太浪费，而且会打断阅读）——
    //    它只在打开页面时抓一次，要看新的就手动刷。
    // ⭐ 一个入口：WebSocket 链路测试页（`ws://` 不能在地址栏敲，得有这一页）
    let ws_link = "<p class=\"muted\">链路测试：<a href=\"/ws-test\">WebSocket 探针</a> \
                   —— 连上看 <code>carrier=</code>（wifi/usb）和每次心跳的 RTT。</p>";
    // ⭐ 那个折叠块**默认展开**：日志本来就该一眼看见（原来折叠着 → 用户以为"没有了"）
    let log = log.replace("<details>", "<details open>");
    let log_link = "<p class=\"muted\">日志：<a href=\"/log\">单独一页看</a>（会自己刷新）—— 下面也有一份。</p>";
    // ⭐ 日志块 + 那两个链接**放到 `#live` 外面**（第三个参数）——
    //    ⛔ 放进 `inner` 的话，5 秒后 `/api/debug` 一回来它们就**整个没了**（见 `page_shell` 头）
    page_shell(Mode::Debug, &render_debug_cards(g),
               &format!("{ws_link}\n{log_link}\n{log}"))
}

/// 调试模式那一组卡片的**片段**（不含日志）。
pub(crate) fn render_debug_cards(g: Group) -> String {
    let all = build_cards();
    let panels = build_panels();                 // ⚠️ 只给 subtabs 用（它要的是面板 ✓）
    let tabs = render_subtabs(&panels, g);
    let mut cards = String::new();
    // ⭐⭐ 逐**【卡】**渲染（[D-060]）—— 卡 = 面板 + 两个面板层的事实（key / cad ✓）
    for c in all.iter().filter(|c| c.panel.group == g) {
        cards.push_str(&card_html(c));
    }
    // ⚠️ 这里**只返回卡片**，不套 page_shell —— 它是给局部刷新用的片段。
    //    （踩过：改名时把原来的 page_shell 调用留在里面了，于是
    //      `/api/debug` 每次返回**整页**，而 JS 把整页塞进 #live ——
    //      页面上就出现了两个页头。**"片段"和"整页"必须泾渭分明。**）
    format!("{tabs}\n<div class=\"grid\">\n{cards}</div>")
}

/// ⭐⭐ **一张卡的 HTML**（[D-060] 抽出来的）—— 整组那支和"只渲染一张"那支**都走它**：
///   ⛔ 抄成两份的话，改一处漏一处（那正是本仓反复撞的形状 ✓）
pub(crate) fn card_html(c: &Card) -> String {
    // ⭐⭐ 卡分两段（[D-060] 第 3 步）：
    //    · 【live】⭐ **活的东西住这儿**（嵌一页 / 以后放波形）—— 渲染一次，**客户端从不替换** ✓
    //      ⚠️⚠️ 这是硬要求：面板那块是会重绘的 ⇒ 活元素若跟着重绘，**每刷一次就重开一次** ✗
    //         （`/live` 当初做成单独一页就是这个原因 ✓）
    //    · 【vals】数值 / 判据 / 按钮 / 说明 —— ⭐ **照这张卡自己的档刷** ✓（端点只回这一段 ✓）
    //      ⭐⭐ 而它**自己又分两段**（[D-060] 第 2 步）：【现在】· 【判断 · 账】✓
    let live = if c.live.is_empty() {
        String::new()
    } else {
        // ⚠️ 嵌进来那一页要**带 token**（同页面那两条鉴权路 ✓ —— 子资源请求不带页面凭据 ✗）
        format!(
            "<div class=\"live\" data-live=\"1\"><iframe src=\"{}?token={}\" \
             title=\"{}（活）\" loading=\"eager\"></iframe></div>",
            c.live,
            crate::cam_token(),
            html_escape(&c.panel.title)
        )
    };
    // ⭐⭐ 两个节拍都**摆在 DOM 上**（一张卡最多两段 ⇒ 最多两个数 ✓）——
    //    ⛔ 不在 JS 里再抄一份档位表 ✓；⛔ 没拆的卡就**不写** `data-chk`
    //    （写个空的会让 JS 那边"以为有这一段" ✗）
    let chk_attr = if card_splits(c) {
        format!(" data-chk=\"{}\"", c.cad.chk_secs())
    } else {
        String::new()
    };
    let section_head = format!(
        "<section class=\"card\" data-key=\"{key}\" data-cad=\"{cad}\"{chk_attr}>",
        key = c.key,
        cad = c.cad.secs()
    );
    format!("{section_head}{live}<div class=\"vals\" data-vals=\"1\">{}</div></section>\n", card_vals(c))
}

/// ⭐⭐ 这张卡要**拆成两段**吗（[D-060] 第 2 步）—— **一个判据，渲染与端点共用** ✓
///   ① 卡的**快档真的比慢档快**（`Cadence::splits` ✓）——
///      否则拆开只是**多一次请求、零收益**（🧪 `soc`/`accel` 是 `Slow` 5 s ⇒ 拆了个 5 s 出来）
///   ② 而且**真有一行**是"判断 / 账"（否则拆出来是个**空段** ⇒ 白发请求 + 一个空标题 ✗）
///   ⚠️ 两条都过才算 ⇒ 这一处判据决定了"DOM 上有没有第二个区、有没有第二个计时器" ✓
pub(crate) fn card_splits(c: &Card) -> bool {
    c.cad.splits() && c.panel.rows.iter().any(|r| r.chk)
}

/// ⭐ 这一段该装**哪些行**（[D-060] 第 2 步）——
///   · **拆了** ⇒ 按 `chk` 分：【现在】= 没标的 · 【判断 · 账】= 标了的 ✓
///   · **没拆** ⇒ **全都在【现在】那一段**（⛔ 一行都不许掉 —— 掉了就是"看着少一行" ✗）
/// ⚠️ 两条合起来 ⇒ **每一行恰好住在某一段里一次**（`每一行只落一段_且只落一次` 那条钉着 ✓）
fn part_rows(c: &Card, want_chk: bool) -> Vec<&Row> {
    let split = card_splits(c);
    c.panel
        .rows
        .iter()
        .filter(|r| if want_chk { split && r.chk } else { !split || !r.chk })
        .collect()
}

/// 行那一块（⭐ **只此一处** —— 两段共用它，⛔ 抄两份 = 改一处漏一处 ✓）
fn rows_html(c: &Card, want_chk: bool) -> String {
    let mut rows = String::new();
    for r in part_rows(c, want_chk) {
        let dot = match r.state {
            Some(s) => format!("<span class=\"dot {} {}\">{}</span>", s.cls(), s.cls(), s.icon()),
            None => String::new(),
        };
        let hint = match &r.hint {
            Some(x) => format!("<span class=\"hint\">{}</span>", html_escape(x)),
            None => String::new(),
        };
        rows.push_str(&format!(
            "<div class=\"row\"><span class=\"k\">{}</span><span class=\"v\">{}{}{}</span></div>",
            html_escape(&r.label), dot, html_escape(&r.value), hint
        ));
    }
    rows
}

/// ⭐⭐ 【vals】那一整块的 HTML（[D-060] 第 2 步之后 = **最多两个区**）——
///   ⛔ 别把 live 区放进来（那一换就把流重开了 ✗）
///   ⭐ **没拆的卡只有【现在】那一个区** ⇒ DOM 上只有一个区、JS 只起一个计时器 ✓
pub(crate) fn card_vals(c: &Card) -> String {
    let now = format!("<div data-region=\"now\">{}</div>", card_now(c));
    if !card_splits(c) {
        return now;
    }
    format!("{now}<div class=\"chk\" data-region=\"chk\">{}</div>", card_chk(c))
}

/// ⭐ 【现在】那一段的**内容**（卡头 + 读数 + 那一帧的图/矩阵/电平条 + 按钮 + 说明 ✓）
///   —— `/api/card/<key>`（不给 `part`）回的就是它 ✓
///   ⭐ 卡头也在这儿：状态点/芯片是**会变的**（good→warning ✓）⇒ 它必须跟着【现在】这一档刷 ✓
///   ⚠️ 按钮也在这儿（**不是**放判断那一段）：`on/off` 会变（录完之后「下载」才亮 ✓）
///      ⇒ 慢一档就会出现"按了没反应"的形状 ✗
pub(crate) fn card_now(c: &Card) -> String {
    let p = &c.panel;
    let acts: String = p
        .actions
        .iter()
        .map(|a| {
            if !a.on {
                format!("<span class=\"btn off\">{}</span>", a.label)
            } else if a.nav {
                // ⭐ 导航/下载类：**什么都不加**。加了 onclick 就下不来了。
                format!("<a class=\"btn\" href=\"{}\">{}</a>", a.href, a.label)
            } else {
                // ⭐ 动作类：走 fetch、不跳页（跳页会把模式/滚动位置全丢掉）。href 留着当无 JS 的退路。
                format!("<a class=\"btn\" href=\"{}\" onclick=\"return act(this)\">{}</a>", a.href, a.label)
            }
        })
        .collect();
    let acts = if acts.is_empty() { String::new() } else { format!("<div class=\"acts\">{acts}</div>") };
    // ⭐ core 只描述"**有什么**"（一张图 / 一个矩阵 / 一个电平条），怎么画是这一层的事 ✓
    let body = match &p.body {
        Some(Body::Image { path, w, h }) => nv12_to_data_uri(path, *w, *h).unwrap_or_default(),
        Some(Body::Grid8x8 { cells }) => render_tof_grid(cells),
        Some(Body::Meter { dbfs }) => render_meter(*dbfs),
        None => String::new(),
    };
    let note = match &p.note {
        Some(n) => format!("<p class=\"cnote\">{}</p>", html_escape(n)),
        None => String::new(),
    };
    let (s_title, s_word) = state_word(p.state);
    // ⭐ 两个数据属性（`data-key` / `data-cad` / `data-chk`）挂在 **section** 上（见 `card_html` ✓）——
    //    它们不在这一段里：这一段是**会被替换的内容** ✓
    format!(
        "<div class=\"chead\">\
           <span class=\"dot {cls}\">{ic}</span><b>{title}</b>\
           <span class=\"chip\">{bus}</span>\
           <span class=\"chip cad\">{cadlab}</span>\
           <span class=\"cstate {cls}\"{s_title}>{s_word}</span>\
         </div>\
         <div class=\"rows\">{rows}</div>{body}{acts}{note}",
        cls = p.state.cls(),
        ic = p.state.icon(),
        title = html_escape(&p.title),
        bus = p.bus,
        cadlab = c.cad.label(),
        rows = rows_html(c, false),
    )
}

/// ⭐⭐ 【判断 · 账】那一段的内容（[D-060] 第 2 步）—— `/api/card/<key>?part=chk` 回它 ✓
///   ⛔ **只有 `card_splits` 为真时才有这一段**（调用方那个判据管着 ✓）
///   ⭐ 那句小标题是**给人看的**：它得说清"为什么这几行比上面那几行慢" ✓
///     ⚠️ 秒数**从那一档现取**（`chk_secs`）—— ⛔ 别在文案里手抄一个 5 ✗（改档时会漏这一处）
pub(crate) fn card_chk(c: &Card) -> String {
    format!(
        "<p class=\"chkcap\">判断 · 账 · 每 {} 秒</p><div class=\"rows\">{}</div>",
        c.cad.chk_secs(),
        rows_html(c, true)
    )
}

/// 一张卡的两段（[D-060] 第 2 步）—— 端点用它说明"要哪一段" ✓
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Part {
    /// 【现在】（读数 / 卡头 / 按钮 / 说明）—— **不给 `part` 时的默认** ✓
    Now,
    /// 【判断 · 账】（[D-060] 第 2 步 · 走慢档 ✓）
    Chk,
}

/// 端点**给不了**的两种情形 —— ⚠️ **分开说**（"没这张卡" ≠ "这张卡没有这一段" ✓）
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum CardMiss {
    /// 压根没有这个键的卡
    NoCard,
    /// 有这张卡，但它**没有【判断 · 账】那一段**（一行判断都没有 / 卡本身就慢 ✓）
    NoPart,
}

/// ⭐⭐ **只渲染一张卡的一段**（[D-060]）—— 给 `/api/card/<key>[?part=chk]` 用。
///   ⭐ 为什么按"卡"分：① 一张卡自己一个节拍（实时那张 1 秒、状态那张 5 秒 ✓）
///     ② ⭐ **别的卡不用重传**；第 2 步之后**同一张卡的另一段也不用** ✓
///   ⛔ 找不到 ⇒ 回 `Err`（调用方**如实说**是哪种找不到 ✓，⛔ 不静默回个空的）
pub(crate) fn render_one_card(key: &str, part: Part) -> Result<(Cadence, String), CardMiss> {
    let all = build_cards();
    let c = all.iter().find(|c| c.key == key).ok_or(CardMiss::NoCard)?;
    match part {
        Part::Now => Ok((c.cad, card_now(c))),
        Part::Chk if card_splits(c) => Ok((c.cad, card_chk(c))),
        Part::Chk => Err(CardMiss::NoPart),
    }
}

/// ⭐ **单独的日志页**（`/log`）—— `Mode::Log` 把 `#live` 的 api 指到 `/api/log`，
/// 所以它**自己刷自己** ✓（看日志就是要看它动）。
/// ⭐ **过滤行**：一排链接，**复用调试子菜单那套**（`tab()` ✓ 零新 JS）。
/// ⚠️ 链接里**两个条件都带着**（换模块时级别不丢 ✓）；
///    而且 `href` 是**真的 URL** ✓ —— 没 JS 时它就是普通跳转，照样能用 ✓
fn log_filter_row(label: &str, opts: &[(String, String, String)], href: impl Fn(&str) -> String) -> String {
    let mut h = format!("<span class=\"muted\">{label}：</span>");
    for (text, val, api) in opts {
        h.push_str(&format!(
            "<a class=\"chip\" href=\"{}\" data-api=\"{}\" onclick=\"return tab(this)\">{}</a> ",
            href(val),
            api,
            html_escape(text)
        ));
    }
    h
}

pub(crate) fn render_log_page(u: &str, m: &str) -> String {
    page_shell(Mode::Log, &log_card(u, m), "")
}

/// ⭐ **时序面板那一页**（`/trace`）—— 把**宿主机上那个面板**嵌进来（iframe）。
///
/// ⚠️⚠️ **面板不在板子上**：`tools/trace-view.py` 跑在**你电脑**上（它要写你电脑的盘、
///    要调你的 VS Code 打开波形）。板子这里**只是给它一个位子** ——
///    🧪 用户 2026-12-06："*工具中时序面板，不能直接嵌入在当前网页内吗？像日志一样*"
///    （⭐ 之前我理解成"只放一条外链"，用户当场纠正过；这次是他要嵌进来）
///
/// ⚠️ **地址只能配**（`WEBD_TRACE_URL`）：板子**不知道**你电脑的 IP，也**探测不到**
///    （它俩不在一个网段）⇒ 没配就**明确说"没配"**，⛔ 不摆一个永远连不上的框。
/// ⚠️ 配了但面板没起来，iframe 里会是浏览器的"连不上"—— 那是**如实**的（面板确实没起）。
pub(crate) fn render_trace_page() -> String {
    let body = match config::trace_url() {
        Some(u) => {
            let ue = html_escape(&u);
            // ⭐ 地址是**谁给的**要标出来：面板自己上报的（跟着变）／配置里写死的（可能过期）
            let from = if config::trace_url_is_runtime() {
                "（⭐ 地址是**面板自己上报**的 —— 它重启/换 IP 都会自动跟）"
            } else {
                "（⚠️ 地址来自 `board/machine.conf` 的 <code>WEBD_TRACE_URL</code> —— \
                 那是**写死**的，面板换了地址就得改；面板一起来就会自动改成上报模式）"
            };
            format!(
                "<div class=\"card\"><h2>时序面板</h2>\
                 <p class=\"muted\">面板跑在 <b>你这台电脑</b>上：<code>{ue}</code>{from}<br>\
                 它要写你电脑的盘、要调你的 VS Code 打开波形，所以**不在板子上**。\
                 这一页只是把它嵌进来。<br>\
                 ⚠️ 面板**没起来**的话，这个框里会显示连不上 —— 那就是它真的没起：\
                 在你电脑上跑 <code>make panel</code>（⭐ 也可以装成自起：<code>make panel-install</code>）。</p>\
                 <p><a class=\"chip\" href=\"{ue}\" target=\"_blank\" rel=\"noopener\">单独窗口打开 ↗</a></p>\
                 <iframe class=\"embed\" src=\"{ue}\" title=\"trace-view 面板\"></iframe></div>"
            )
        }
        None => "<div class=\"card\"><h2>时序面板</h2>\
                 <p class=\"muted\">⚠️ <b>还不知道面板在哪</b> —— 没有可嵌的东西。<br>\
                 ⭐ 正常情况**不用你配**：在你电脑上跑 <code>make panel</code>，\
                 面板启动时会**自己把地址报给板子**（写 <code>/run/webd/trace-url</code>），\
                 这一页就自动接上了。</p>\
                 <p class=\"muted\">想让它写死在配置里也行：`board/machine.conf` 的 webd 那行加 \
                 <code>WEBD_TRACE_URL=http://&lt;你电脑的IP&gt;:8099</code> 再 <code>make apply</code> —— \
                 ⚠️ 但那个地址**重启电脑可能就变了**（推荐还是让面板自己报）。</p></div>"
            .to_string(),
    };
    page_shell(Mode::Trace, &body, "")
}

/// ⭐ **日志那张卡片**（标题 + 说明 + 过滤按钮 + 日志本身）。
///
/// ⚠️⚠️ **`/log`（整页）和 `/api/log`（局部刷新）必须回【同一个形状】**——
///    `#live` 里装的就是**这张卡片**，而 JS 每几秒拿 `innerHTML = 响应` 换掉它。
///    🧪 2026-12-05 用户报「日志我一打开会**一闪而过**」：那会儿 `/api/log` 只回
///      `<pre>` 那一块 ⇒ 页面加载 **200 ms 后**第一次轮询就把**标题、说明、过滤按钮**
///      全抹掉了（只剩日志正文）—— 你刚打开页面，家具就没了。
///    ⭐ 规矩（和 `/api/work` `/api/debug` 一致）：**`#live` 里装什么，那个 api 就回什么**。
pub(crate) fn log_card(u: &str, m: &str) -> String {
    // ⭐ 单元清单：**这个场景装了哪些服务**（从 `/etc/radxa-platform/scenario` 读）+ 内核 + 全部
    //    ⛔ 不"从日志里见过谁列谁"了 —— 那在 syslog 上列的是**程序名**（`audiod.sh`），
    //       和单元名对不上（🧪 用户点 `audiod` 筛出 0 行，见 [D-031]）
    let mut u_opts: Vec<(String, String, String)> = vec![
        ("全部".to_string(), String::new(), format!("/api/log?m={m}")),
        (
            "⭐ 我们的服务".to_string(),
            U_OURS.to_string(),
            format!("/api/log?u={U_OURS}&m={m}"),
        ),
    ];
    for s in scenario_services() {
        u_opts.push((s.clone(), s.clone(), format!("/api/log?u={s}&m={m}")));
    }
    u_opts.push((
        "内核".to_string(),
        U_KERNEL.to_string(),
        format!("/api/log?u={U_KERNEL}&m={m}"),
    ));

    let levels = ["", "warning", "err", "crit"];
    let m_opts: Vec<(String, String, String)> = levels
        .iter()
        .map(|lv| {
            (
                if *lv == "warning" { "▲warning+".to_string() } else if lv.is_empty() { "全部".to_string() } else { format!("{}", lv) },
                lv.to_string(),
                if lv.is_empty() { format!("/api/log?u={u}") } else { format!("/api/log?u={u}&m={lv}") },
            )
        })
        .collect();

    let (lines, src) = log_lines(u, m);
    // ⚠️ **退路了就明说**（⛔ 不静默降级）—— 两个来源的能力**不一样**
    let note = match src {
        LogSrc::Journal => format!(
            "源：{} · 最后 {LOG_LINES} 行 · 每几秒刷一次。\
             ⭐ 过滤是在**源头**做的（`journalctl -u`）—— 所以「某个服务」给的是**它自己的**最后 {LOG_LINES} 行。",
            src.label()
        ),
        LogSrc::Syslog => {
            // ⚠️ 那份文件**可能压根不在** —— 这版起这台机器上 rsyslog 已经关了
            //    （`log.rsyslog = off`，见 board/machine.conf）⇒ 如实说，⛔ 别让人对着空页面猜
            let gone = if std::path::Path::new(SYSLOG).exists() {
                ""
            } else {
                " ⚠️ 而且这个文件**也不在**（`log.rsyslog = off` 把它关掉了吧？）"
            };
            format!(
                "⚠️ 源：{}（**读不到 journald** —— 少 `journalctl` 还是没权限？）{gone}· 最后 {LOG_LINES} 行。\
                 ⚠️ 这份只能 <b>先取最后 {LOG_LINES} 行再筛</b> ⇒ 上面按单元筛**常常一条都筛不到**（那不是「没有问题」）。",
                src.label()
            )
        }
    };

    format!(
        "<div class=\"card\"><h2>日志</h2>\
         <p class=\"muted\">{note}</p>\
         <p>{}</p><p>{}</p>\
         {}</div>",
        log_filter_row("单元", &u_opts, |v| {
            if v.is_empty() { format!("/log?m={m}") } else { format!("/log?u={v}&m={m}") }
        }),
        log_filter_row("级别", &m_opts, |v| {
            if v.is_empty() { format!("/log?u={u}") } else { format!("/log?u={u}&m={v}") }
        }),
        log_pre(&lines)
    )
}

/// ⭐ **我们自己的服务**在 URL 里怎么表示（`u=` 的那个值）。
/// ⚠️ 用 `__` 打头：**单元名不可能长这样**，所以不会和真单元撞；而且是 URL 安全的
/// （⛔ 不用 `@`：那要被百分号编码，而板子那侧的解码路径不值得为它冒险）。
pub(crate) const U_OURS: &str = "__ours";
/// 内核日志（= `journalctl -k`）
pub(crate) const U_KERNEL: &str = "__kernel";

/// 这个场景装了哪些服务 —— ⭐ 从 `/etc/radxa-platform/scenario` 读（场景包写的，权威）
/// ⚠️ 别从日志里"见过谁列谁"：那在 syslog 上列的是**程序名**（`audiod.sh`），
///    和单元名对不上（🧪 用户点 `audiod` 筛出 0 行就是这个，见 [D-031]）。
fn scenario_services() -> Vec<String> {
    fs::read_to_string("/etc/radxa-platform/scenario")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("services=").map(|v| v.to_string()))
        })
        .map(|v| v.split(',').filter(|x| !x.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

/// ⭐ 日志是从哪儿读来的 —— **要如实标在页面上**（退路了就说退路了）
#[derive(PartialEq, Clone, Copy)]
pub(crate) enum LogSrc {
    /// journald（首选）
    Journal,
    /// `/run/log/syslog`（退路）
    Syslog,
}

impl LogSrc {
    pub(crate) fn label(self) -> &'static str {
        match self {
            LogSrc::Journal => "journald（systemd 的日志）",
            LogSrc::Syslog => "/run/log/syslog（rsyslog 那份）",
        }
    }
}

/// ⭐⭐ **首选 journald** —— ⚠️ 只有它能在**源头**按单元/级别过滤。
///
/// 🧪 为什么非它不可（[D-031]）：syslog 那条路是"**先 tail 最后 200 行、再筛**"，
///    而最后 200 行**永远被 systemd/ssh/sudo 占满** ⇒ `u=robotd` **一条都筛不出来**。
///    journald 是 `-u robotd -n 200` = **robotd 自己的最后 200 行** ✓
///
/// 返回 `None` 表示"这条路走不通"（**没装 journalctl / 读不到**）——
/// ⚠️ 那时调用方**退回 syslog 并在页面上说明**，⛔ 不是静默地少一行。
fn journal_lines(u: &str, m: &str) -> Option<Vec<String>> {
    let mut c = std::process::Command::new("journalctl");
    c.args(["--no-pager", "--output=short-iso", "-n", &LOG_LINES.to_string()]);
    match u {
        "" => {}
        U_OURS => {
            // ⭐ "我们的服务" = 这个场景装的每个单元**并集**（`-u a -u b` = 或）
            for s in scenario_services() {
                c.args(["-u", &s]);
            }
        }
        U_KERNEL => {
            c.arg("-k");
        }
        _ => {
            c.args(["-u", u]);
        }
    }
    if let Some(lv) = robot_core::logline::Level::parse(m) {
        // ⚠️ 用 `core` 那份名字（`err` 而不是 `error`）—— 两边只有一处定义
        c.args(["-p", lv.name()]);
    }
    let out = c.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let mut v: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(String::from)
        .collect();
    // ⚠️ 一条都没匹配上时，journalctl 会印一行 `-- No entries --` —— 那不是日志
    v.retain(|l| !l.starts_with("-- No entries"));
    Some(v)
}

/// 退路：`/run/log/syslog`（rsyslog 那份）—— ⚠️ **只能 tail 全部再筛**（见 `journal_lines`）
/// ⭐ 不过滤时照原样返回全部 ✓；过滤时靠 `core::logline` 拆字段（**不是拿正则猜** ✓）
/// ⚠️ 拆不出来的行（内核的 / 换模板之前的老行）：选了过滤条件时**不显示**
/// （判不出它属于谁）；**不选**时**照原样显示** ✓ —— "没显示"和"没有"是两件事
fn syslog_lines(u: &str, m: &str) -> Vec<String> {
    let min = robot_core::logline::Level::parse(m);
    let all = tail(SYSLOG, LOG_LINES);
    if u.is_empty() && min.is_none() {
        return all.lines().map(|s| s.to_string()).collect();
    }
    all.lines()
        .filter(|l| match robot_core::logline::parse(l) {
            Some(p) => {
                (u.is_empty() || p.unit == u) && min.map(|x| p.level.rank() >= x.rank()).unwrap_or(true)
            }
            None => false,
        })
        .map(|s| s.to_string())
        .collect()
}

/// 读日志并**按单元/级别过滤** —— `u`=单元（空=全部，另有 `U_OURS`/`U_KERNEL`）·
/// `m`=最低级别（空=全部）。返回 `(行, 来源)` —— **来源要显示出来**（退路了得说）
pub(crate) fn log_lines(u: &str, m: &str) -> (Vec<String>, LogSrc) {
    match journal_lines(u, m) {
        Some(v) => (v, LogSrc::Journal),
        None => (syslog_lines(u, m), LogSrc::Syslog),
    }
}

/// 日志正文那一块（`<pre class="log">`）—— ⭐ **包壳只此一处**
/// （日志页和调试页那个折叠块都用它 ⇒ 两边的样式/转义**不会各写各的**）
pub(crate) fn log_pre(lines: &[String]) -> String {
    format!("<pre class=\"log\">{}</pre>", html_escape(&lines.join("\n")))
}
