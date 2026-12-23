//! 动作：录音 / 回放 / 抓帧（写请求文件 + 送产物）
//!
//! > 从 `main.rs` 拆出来的（2026-12-02）· ⭐ **行为一字未改**，只是搬家。
//! > ⚠️ 边界是文件里原有的 `// ── XXX ──` 分节（对照过行号，不是机械按行数）。

use crate::*;

/// 动作页：干完自动跳回首页。
///
/// ⭐ 为什么要单独一页：首页每 5 秒自动刷新 —— 动作要是挂在首页上，
///    就会被**每 5 秒重复触发一次**。这样"点一次 = 做一次"。
/// ⭐ 这一页"办完事回哪儿去"（默认回面板 ✓）——
///   ⛔ **只认白名单**（`/` `/h264` `/stream` `/live`）：`back=` 是**从查询串来的值**，
///   直接拿去拼跳转就是**开放跳转** ✗（同"来自浏览器的值进代码前先处理"那条准则 ✓）
fn back_of(q: &str) -> &'static str {
    let want = q
        .split('&')
        .find_map(|kv| kv.strip_prefix("back="))
        .map(url_decode)
        .unwrap_or_default();
    match want.as_str() {
        "/h264" => "/h264",
        "/stream" => "/stream",
        "/live" => "/live",
        // ⭐ [D-060] 第 3 步：面板那页也得能当"回去的地方" ——
        //    这样「看一会儿」按下去**留在面板**（卡里的活区就开始播 ✓ = 对面 §④ 那条 ✓）
        "/debug" => "/debug",
        _ => "/",
    }
}

pub(crate) fn render_action(title: &str, note: &str, wait: u64, back: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="refresh" content="{wait}; url={back}">
<title>{title}</title>
<style>
  body {{ margin:0; background:#0b0b0b; color:#efefef;
         font:14px/1.65 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace; }}
  .wrap {{ max-width:620px; margin:0 auto; padding:34px 18px; }}
  h1 {{ font-size:17px; margin:0 0 12px; }}
  p {{ color:#9c9c9c; }} code {{ color:#efefef; }}
  a {{ color:#84b9f3; }}
</style></head><body><div class="wrap">
<h1>{title}</h1><p>{note}</p>
<p><a href="/">← 回状态页</a>（{wait} 秒后自动回去）</p>
</div></body></html>"#
    )
}

pub(crate) fn do_action(s: &mut TcpStream, cmd: &str, title: &str, note_ok: &str, wait: u64) -> std::io::Result<()> {
    let body = match write_request(&request_line(cmd, now_ms())) {
        Ok(()) => render_action(title, note_ok, wait, "/"),
        Err(e) => render_action(
            "⚠️ 请求没发出去",
            &format!(
                "写不了 <code>{AUDIO_REQ}</code>：{}<br>\
                 ⚠️ webd 的 unit 里有 <code>RuntimeDirectory=webd</code> 吗？\
                 （没有的话它没权限在自己的 /run 目录里建文件）",
                html_escape(&e.to_string())
            ),
            8,
            "/",
        ),
    };
    respond(s, 200, "text/html; charset=utf-8", &body)
}

pub(crate) fn action_rec(s: &mut TcpStream) -> std::io::Result<()> {
    do_action(
        s,
        "rec",
        "🎙 正在录音…",
        &format!(
            "录 <b>{REC_SECS} 秒</b>。⚠️ 这几秒里<b>电平条会停</b> —— 麦克风被让出去了（独占的必然代价）。<br>\
             录完回到状态页，就能<b>下载</b>（在电脑上听）或<b>回放</b>（机器边上的人听）。"
        ),
        REC_SECS as u64 + 4,
    )
}

pub(crate) fn action_play(s: &mut TcpStream) -> std::io::Result<()> {
    do_action(
        s,
        "play",
        "🔊 正在回放…",
        "把最近录的那一段从扬声器放出来。⚠️ <b>这一段只有机器边上的人听得到</b> —— 你要听请点「下载」。",
        10,
    )
}

/// 抓一帧（把请求写进 camd 的命令寄存器）。
/// ⭐ 「盯着看（租约）」的参数 —— ⚠️⚠️ **先解析成数字、再拼请求串**：
///    这些值来自**浏览器**（会百分号编码）⇒ 同 D-035 那条纪律：**先解码、再校验**，
///    ⛔ 绝不把原始字符串拼进请求文件（那是"注入"那条路）
fn watch_params(q: &str) -> Result<(u32, String, String), String> {
    let get = |k: &str| {
        let pfx = format!("{k}=");
        q.split('&')
            .find_map(|kv| kv.strip_prefix(pfx.as_str()))
            .map(url_decode)
            .unwrap_or_default()
    };
    let secs: u32 = get("secs")
        .parse()
        .map_err(|_| "secs 得是个整数".to_string())?;
    if !(1..=600).contains(&secs) {
        return Err(format!("secs 得在 1..600 之间（收到的是 {secs}）"));
    }
    // fps：**空 = 用 camd 的默认**（0.2）；给了就必须在 (0, 1]
    let raw = get("fps");
    let fps = if raw.is_empty() {
        String::new()
    } else {
        let v: f64 = raw.parse().map_err(|_| "fps 得是个数".to_string())?;
        if !(v > 0.0 && v <= 1.0) {
            return Err(format!(
                "fps 得在 (0, 1] 之间（收到的是 {v}）—— 🧪 单帧机制的天花板就是 1 fps"
            ));
        }
        format!(" fps={v}")
    };
    let mode = match get("mode").as_str() {
        "" | "snap" => String::new(),
        "stream" => " mode=stream".to_string(),
        other => return Err(format!("mode 不认识：{other}（只认 snap / stream）")),
    };
    Ok((secs, fps, mode))
}

pub(crate) fn action_watch(s: &mut TcpStream, q: &str) -> std::io::Result<()> {
    let back = back_of(q);
    let body = match watch_params(q) {
        Err(msg) => render_action(
            "⚠️ 这条请求没收下",
            &format!("{}（⛔ 什么都不写）", html_escape(&msg)),
            6,
            back,
        ),
        Ok((secs, fps, mode)) => {
            let line = format!("ts={} cmd=watch secs={}{}{}", now_ms(), secs, fps, mode);
            match write_request_to(CAM_REQ, &line) {
                Ok(()) => render_action(
                    "🎬 开始看…",
                    &format!(
                        "看 <b>{secs} 秒</b>{}。⭐ <b>到点它会自己停</b>（⛔ 不用记得关）—— \
                         这期间摄像头那块会跟着换帧。<br>\
                         ⚠️ 想看得更勤，把页面右上那个**刷新间隔**调小（页面刷新多快，看到的就多快）。",
                        fps
                    ),
                    2,
                    back,
                ),
                Err(e) => render_action(
                    "⚠️ 请求没发出去",
                    &format!("写不了 <code>{CAM_REQ}</code>：{}", html_escape(&e.to_string())),
                    8,
                    back,
                ),
            }
        }
    };
    respond(s, 200, "text/html; charset=utf-8", &body)
}

/// 「停止看」—— ⚠️ 它只是**提前**结束；⛔ 不靠它兜底（兜底是租约自己的超时）
pub(crate) fn action_watch_stop(s: &mut TcpStream, q: &str) -> std::io::Result<()> {
    let back = back_of(q);
    let body = match write_request_to(CAM_REQ, &format!("ts={} cmd=stop", now_ms())) {
        Ok(()) => render_action("■ 停了", "已经让它别看了。", 2, back),
        Err(e) => render_action(
            "⚠️ 请求没发出去",
            &format!("写不了 <code>{CAM_REQ}</code>：{}", html_escape(&e.to_string())),
            8,
            back,
        ),
    };
    respond(s, 200, "text/html; charset=utf-8", &body)
}

pub(crate) fn action_cam(s: &mut TcpStream) -> std::io::Result<()> {
    let body = match write_request_to(CAM_REQ, &format!("ts={} cmd=snap", now_ms())) {
        Ok(()) => render_action(
            "📷 正在抓帧…",
            "抓完这一页会自己更新（新帧带新的时间戳，图会跟着换）。",
            5,
            "/",
        ),
        Err(e) => render_action(
            "⚠️ 请求没发出去",
            &format!("写不了 <code>{CAM_REQ}</code>：{}", html_escape(&e.to_string())),
            8,
            "/",
        ),
    };
    respond(s, 200, "text/html; charset=utf-8", &body)
}

// ── ⭐⭐ 「人看」那条流（1.1b）：`multipart/x-mixed-replace` 的 MJPEG ──────────
//
//   ⭐ 为什么是 MJPEG（而不是 H.264）：**每帧独立** ⇒ 丢一帧不花屏、实现最简单、
//      浏览器 `<img>` 原生就吃 ✓（H.264 要 MSE/WebRTC 那一套 ✗，留给"硬件编码"那一步 ✓）
//   ⚠️ 鉴权自动走 `?token=`（见 http.rs 那段）—— 因为 `<img>` **加不了请求头** ✗
//   ⚠️ 这个流**只发"变了的那一帧"**（拿 mtime+长度当版本号 ✓）：producer 出多快就多快，
//      ⛔ 不在服务端自己造帧率（那只会把同一张图重复发 ✗）
pub(crate) fn serve_cam_mjpg(s: &mut TcpStream) -> std::io::Result<()> {
    const BOUND: &str = "radxa-frame";
    const MAX_SECS: u64 = 1800; // ⚠️ 硬顶：再长也不占着这条连接（⛔ 防忘记关）
    let head = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: multipart/x-mixed-replace; boundary={BOUND}\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n"
    );
    s.write_all(head.as_bytes())?;
    let t0 = std::time::Instant::now();
    let mut last: Option<(std::time::SystemTime, u64)> = None;
    while t0.elapsed().as_secs() < MAX_SECS {
        let meta = match fs::metadata(CAM_JPG) {
            Ok(m) => m,
            Err(_) => {
                std::thread::sleep(std::time::Duration::from_millis(200));
                continue;
            }
        };
        let ver = (meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len());
        if Some(ver) == last {
            std::thread::sleep(std::time::Duration::from_millis(30));
            continue;
        }
        let bytes = match fs::read(CAM_JPG) {
            Ok(b) if b.len() > 4 => b,
            _ => {
                std::thread::sleep(std::time::Duration::from_millis(100));
                continue;
            }
        };
        last = Some(ver);
        // ⭐ 把这一帧的**采集时刻**（单调 µs）摆在 part 头里 ⇒ 谁拿到都能算延迟 ✓
        let mono = fs::read_to_string(CAM_STATUS_FILE)
            .ok()
            .and_then(|raw| cam_status_parse(raw.lines().next().unwrap_or("")))
            .map(|c| c.frame_ts_us)
            .unwrap_or(0);
        let part = mjpeg_part(BOUND, &bytes, mono);
        if s.write_all(&part).is_err() {
            return Ok(()); // ⭐ 客人走了（写不动了）⇒ 收工 ✓
        }
        let _ = s.flush();
    }
    Ok(())
}

/// 一个 part 的字节（⭐ 单独一个函数 ⇒ **可单测** ✓：形状是契约）
pub(crate) fn mjpeg_part(bound: &str, jpeg: &[u8], mono_us: u64) -> Vec<u8> {
    let mut v = Vec::with_capacity(jpeg.len() + 128);
    v.extend_from_slice(format!("--{bound}\r\n").as_bytes());
    v.extend_from_slice(b"Content-Type: image/jpeg\r\n");
    v.extend_from_slice(format!("Content-Length: {}\r\n", jpeg.len()).as_bytes());
    // ⭐ 自定义头：这一帧的采集时刻（单调 µs）—— 同机对齐用 ✓（⛔ 别拿它跟浏览器墙钟比 ✗）
    v.extend_from_slice(format!("X-Frame-Mono-Us: {mono_us}\r\n\r\n").as_bytes());
    v.extend_from_slice(jpeg);
    v.extend_from_slice(b"\r\n");
    v
}

/// `?token=` 那个（⚠️ `<img>` 加不了请求头 ⇒ 只能走 URL ⇒ token 得注进页面 ✓）
// ── ⭐⭐ H.264 那条流（[D-054]）：端点 + 页面 ─────────────────────────────

/// `/api/h264?since=N` —— **只回比 N 新的那几个包** ✓（页面靠轮询它拿流 ✓）
///
/// ⚠️⚠️ **为什么不是 JSON**（⭐ 本仓自己的规矩，见 `http.rs` 那段注释）：
///    webd **零依赖** ⇒ 手写 JSON 就得**自己做转义**（"容易出洞" ✗）⇒
///    ⭐ 这里回 **`text/plain` 定长帧**，每个字段**天然不需要转义** ✓：
///
/// ```text
///   LIVE 1                 ← 0 = 那条没在流（`camd` 租约结束会把目录删掉 ✓）
///   LAST 123               ← 目前最新的序号（页面拿它当下一轮的 since ✓）
///   C 123 0 82770400 6580  ← idx · eoi · ts_us · 负载字节数
///   <base64>               ← 负载（base64 里没有引号/反斜杠 ⇒ ⛔ 不用转义 ✓）
/// ```
/// ⚠️ 页面那边**只读这几行 + 取一行 base64** ⇒ 不需要 JSON 解析器 ✓（同 `/api/work` 那套思路 ✓）
pub(crate) fn serve_h264_api(s: &mut TcpStream, query: &str) -> std::io::Result<()> {
    let since: u32 = query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == "since")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);

    let mut out = String::new();
    let dir = std::path::Path::new(CAM_H264_DIR);
    if !dir.is_dir() {
        // ⚠️ **如实说"没在流"**（⛔ 不是错误码 —— 那是正常状态：没人要就不出 ✓）
        out.push_str("LIVE 0\nLAST 0\n");
        return respond(s, 200, "text/plain; charset=utf-8", &out);
    }
    // ⭐ 文件名是 **6 位补零**的 ⇒ **字典序就是数字序** ✓（⛔ 不用解析再排 ✓）
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|it| it.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
        .unwrap_or_default();
    names.retain(|n| n.ends_with(".nal"));
    names.sort();
    let last: u32 = names.last().and_then(|n| n.trim_end_matches(".nal").parse().ok()).unwrap_or(0);
    out.push_str(&format!("LIVE 1\nLAST {last}\n"));
    // ⚠️ 一次最多回这么多：页面掉队时不至于把一条响应撑爆 ✓（它拿 `LAST` 追下一批 ✓）
    //   ⭐⭐ `since` 的语义 = 「**我下一个想要的下标**」⇒ 用 **`>=`**（⛔ 不是 `>`）——
    //      🧪 2026-12-17 第一版写成 `>` ⇒ **`since=0` 起步时把第 0 号包（那个 IDR）滤掉了** ✗
    //      ⇒ 页面会"一直等到下一个关键帧"（默认 GOP=60 ⇒ **白等最多 3 秒** ✗）
    const MAX: usize = 120;
    let idx_of = |n: &String| n.trim_end_matches(".nal").parse::<u32>().ok();
    let fresh: Vec<&String> = names.iter().filter(|n| idx_of(n).map(|i| i >= since).unwrap_or(false)).collect();
    let skip = fresh.len().saturating_sub(MAX);
    for n in &fresh[skip..] {
        let raw = match fs::read(dir.join(n)) { Ok(r) => r, Err(_) => continue };
        // 头一行：`PKT <len> <eoi> <idx> <ts_us>`（camh264 写的那份 ✓）
        let nl = match raw.iter().position(|b| *b == b'\n') { Some(i) => i, None => continue };
        let head = String::from_utf8_lossy(&raw[..nl]);
        let f: Vec<&str> = head.split(' ').collect();
        if f.len() < 5 || f[0] != "PKT" { continue }
        let payload = &raw[nl + 1..];
        out.push_str(&format!("C {} {} {} {}\n", f[3], f[2], f[4], payload.len()));
        out.push_str(&robot_core::ws::b64_encode(payload));
        out.push('\n');
    }
    respond(s, 200, "text/plain; charset=utf-8", &out)
}

/// `/h264` —— ⭐ **看流那一页**（[D-054] 起 · [D-057] 改成 MSE）
///
/// ⭐⭐ 为什么用 **MSE（MediaSource + fMP4）**而不是 WebCodecs：
///    WebCodecs **只在【安全上下文】里才有** ⇒ `http://<板子IP>` 拿不到 ⇒ **手机看不了** ✗
///    而 `MediaSource` **两种上下文里都有**（🧪 localhost 与裸 IP 都 true）⇒ 裸地址直接开就能看 ✓
///    ⚠️ 页面那一大堆封装的活（Annex-B ⇒ fMP4）在 `stream_page.js` 里 ——
///       ⭐ 用 `include_str!` **编进二进制**（零依赖那条不变 ✓），而且**不用再转义 `{}`** ✓
/// ⚠️ 播不了的时候**自动换 JPEG 那条**（`/cam.mjpg` 是 `<img>`、任何浏览器都能显示 ✓）
///    ⇒ ⛔ 绝不"黑屏不说" ✓（页面自己会写清走的哪条、为什么）
pub(crate) fn serve_h264_page(s: &mut TcpStream, q: &str) -> std::io::Result<()> {
    let token = cam_token();
    /* ⭐⭐ 这一页的**变体全是参数**（用户 2026-12-19 定的：面板少按钮、变体走参数 ✓）：
     *   `?play=mjpeg`   强制走 JPEG 那条（浏览器不支持 MSE / 想省事时用 ✓）
     *   `?secs=`/`mode=` 只在"▶ 开始看"那个链接里用（默认从配置读 ✓）*/
    let forced = q.split('&').any(|kv| kv == "play=mjpeg");
    let secs = cfg("WEBD_CAM_SECS")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|v| (1..=600).contains(v))
        .unwrap_or(30);
    let mode = match cfg("WEBD_CAM_MODE").as_deref() {
        Some("snap") => "snap",
        _ => "stream",
    };
    let body = format!(
        r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>看流（H.264 · VPU）</title>
<style>
 body {{ margin:0; background:#0b0b0b; color:#efefef;
        font:14px/1.65 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace; }}
 .wrap {{ max-width:860px; margin:0 auto; padding:16px 14px; }}
 video, img {{ width:100%; background:#000; border:1px solid #242424; display:block; }}
 .note {{ color:#9c9c9c; }} .bad {{ color:#ef4b4b; }}
</style></head><body><div class="wrap">
<h3>看流（H.264 · VPU 编码）</h3>
<p class="note" id="ops">
  <a href="/watch?secs={secs}&mode={mode}&back=%2Fh264">▶ 开始看（{secs} 秒 · {mode_txt}）</a> ·
  <a href="/watch?secs={secs}&mode=snap&fps=1&back=%2Fh264">省电地看（1 fps）</a> ·
  <a href="/watch-stop?back=%2Fh264">■ 停</a> ·
  <a href="/h264{other}">强制 JPEG</a>
</p>
<p class="note">板子**只在租约里**出流 —— 上面那一排就是这条租约的**参数**（⛔ 面板上不再堆按钮 ✓）</p>
<p id="st" class="note">…</p>
<video id="v" muted autoplay playsinline></video>
<img id="img" alt="正在等第一帧…" style="display:none">
<p class="note" id="hint"></p>
<script>
window.RS_TOKEN = "{token}";
window.RS_FORCE_MJPEG = {forced};
{js}
</script></div></body></html>
"#,
        token = token,
        js = include_str!("stream_page.js"),
        secs = secs,
        mode = mode,
        mode_txt = if mode == "snap" { "省电" } else { "30 fps" },
        other = if forced { "" } else { "?play=mjpeg" },
        forced = forced
    );
    respond(s, 200, "text/html; charset=utf-8", &body)
}

pub(crate) fn cam_token() -> String {
    // ⚠️⚠️ **要 base64** —— 凭据文件里是 `user:pass`，而 Basic 那一头要的是它的 base64 ✓
    //    🧪 我第一版把**原文**注进了页面 ⇒ 浏览器拿 `?token=k:xxxx` 去问 ⇒ 服务端拼成
    //    `Basic k:xxxx`（不是合法 base64）⇒ **401** ✗
    //    ⭐ 而我自己测的时候用的是 **Basic 头**（那条路一直是好的）⇒ 🔁
    //    **"我这边测过"和"浏览器那条路"是两条路**（同 [D-035] 那条准则）。
    //    ⭐ 照 `wstest.rs` 那条（它早就把这件事做对了 ✓）：用 core 里现成的编码 ✓
    fs::read_to_string(AUTH_FILE)
        .map(|s| robot_core::ws::b64_encode(s.trim().as_bytes()))
        .unwrap_or_default()
}

/// ⭐ **看流那一页**（⚠️ 单独一页：面板那块是每 5 秒换 innerHTML 的 ⇒ 流放进去会被反复重开 ✗）
pub(crate) fn serve_live_page(s: &mut TcpStream) -> std::io::Result<()> {
    let token = cam_token();
    let body = format!(
        r#"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>看流（JPEG）</title>
<style>
  body {{ margin:0; background:#0b0b0b; color:#efefef;
         font:14px/1.65 ui-monospace,SFMono-Regular,Menlo,Consolas,monospace; }}
  .wrap {{ max-width:760px; margin:0 auto; padding:20px 16px; }}
  img {{ width:100%; image-rendering:pixelated; background:#000; border:1px solid #242424; }}
  .note {{ color:#9c9c9c; }}
  a {{ color:#84b9f3; }}
</style></head><body><div class="wrap">
<h1>看流（灰度 JPEG）</h1>
<p class="note">这就是「<b>人看</b>」那条路：板子每拍编一张 JPEG（软件编码），这里按 <code>multipart/x-mixed-replace</code> 收。<br>
⚠️ 流畅度 = <b>出图的速度</b>（板子上每拍一张要 12–48 ms，所以现在大约 4 张/秒）。</p>
<img src="/cam.mjpg?token={token}" alt="正在等第一帧…">
<p class="note">⚠️ 没在跑「盯着看」的时候，这里会停在<b>最后一张</b>上（那是对的：没人要就不出图 ✓）。<br>
<a href="/">← 回状态页</a></p>
</div></body></html>"#
    );
    respond(s, 200, "text/html; charset=utf-8", &body)
}

/// 把摄像头那一帧的 **Y 平面**当灰度图回出去。
/// ⭐ 缓存 60 秒：URL 里带 `?t=<毫秒>`，同一帧内容不变 —— 不缓存就是每次刷新重传 300 KB。
pub(crate) fn serve_cam_bmp(s: &mut TcpStream) -> std::io::Result<()> {
    let st = fs::read_to_string(CAM_STATUS_FILE)
        .ok()
        .and_then(|raw| cam_status_parse(raw.lines().next().unwrap_or("")));
    let (w, h) = match &st {
        Some(s) if s.w > 0 && s.h > 0 => (s.w, s.h),
        _ => (640, 480),
    };
    match fs::read(CAM_FRAME) {
        Ok(f) if f.len() >= w * h => {
            let bmp = nv12_y_to_bmp(&f[..w * h], w, h);
            respond_bytes_ttl(s, 200, "image/bmp", &bmp, 60)
        }
        Ok(_) => respond(s, 404, "text/plain; charset=utf-8", "帧是空的\n"),
        Err(_) => respond(s, 404, "text/plain; charset=utf-8", "还没有抓过帧\n"),
    }
}

/// 把录音当二进制回出去。⚠️ 它和别的路由一样**在鉴权之后** —— 录音不是公开的。
pub(crate) fn serve_wav(s: &mut TcpStream) -> std::io::Result<()> {
    match fs::read(AUDIO_WAV) {
        // 44 是 WAV 头 —— 比它还小就说明没录到东西
        Ok(b) if b.len() > 44 => respond_bytes(s, 200, "audio/wav", &b),
        Ok(_) => respond(s, 404, "text/plain; charset=utf-8", "录音文件是空的\n"),
        Err(_) => respond(s, 404, "text/plain; charset=utf-8", "还没有录音\n"),
    }
}
