/* stream_page.js —— 「看流」那一页的 JS（网页侧 · 原生 JS · 零依赖 ✓）
 *
 * ⭐⭐ 为什么从 WebCodecs 换成 **MSE（MediaSource + fMP4）**（[D-057]）：
 *   WebCodecs **只在【安全上下文】里才有**（`https://` 或 `http://localhost`）——
 *   `http://<板子IP>` **不算** ⇒ ⭐ **手机、平板直接打开板子地址拿不到那个 API** ✗✗
 *   而 `MediaSource` **两种上下文里都有**（🧪 实测：localhost 与裸 IP 两边都是 true ✓）
 *   ⇒ 换它 ⇒ **裸地址直接开就能看**，⛔ 不用隧道、不用改浏览器设置 ✓
 *
 * ── 板子那边给的是什么（决定了这边要做什么）────────────────────────
 *   `/api/h264?since=N` 回 text/plain：`LIVE 0|1` · `LAST <号>` · 每个包两行
 *   （`C <号> <eoi> <ts_µs> <字节>` + 一行 base64 负载 ✓）· 包是 **Annex-B** ✗
 *   而 MSE 要 **fMP4**（init 段带 avcC + 一段段 moof/mdat）⇒ ⭐ **这一页自己封一下** ✓
 *   ⭐⭐ 好在 `camh264` 现在**每个 IDR 包都重复带上 SPS/PPS**（[D-054] 续 ✓）
 *      ⇒ 中途进来的观众**随时**能从任意一个 IDR 建出 init 段 ✓（⛔ 不用等流重开 ✓）
 *      ⇒ 那两份参数集**挑出来喂 avcC**、样本里**剥掉**（avc1 的样本是"4 字节长度前缀" ✓）
 *
 * ── 播不了的时候（⛔ 绝不黑屏不说）────────────────────────────────
 *   MSE 那条要 `isTypeSupported('video/mp4; codecs="avc1.…"')` ✓；
 *   拿不到 ⇒ ⭐ **自动换成 JPEG 那条**（`/cam.mjpg`，就是个 `<img>` ——
 *   ⛔ 它不受安全上下文那套限制 ⇒ **任何浏览器都能显示** ✓）并在页面上**说清现在走的哪条、为什么** ✓
 */

(function () {
  var TOKEN = window.RS_TOKEN || '';
  var st = document.getElementById('st');
  var hint = document.getElementById('hint');
  var video = document.getElementById('v');
  var img = document.getElementById('img');

  var since = 0, pkts = 0, frames = 0, tsBack = 0;
  var mode = '';                 /* '' | 'mse' | 'mjpeg' */
  var ms = null, sb = null, objUrl = null, seqNo = 0;
  var sps = null, pps = null, codec = '', vw = 0, vh = 0;
  var lastTsUs = 0, initDone = false, pending = [];

  /* ── 字节小工具 ─────────────────────────────────────────────── */
  function b64bytes(b) {
    var s = atob(b), u = new Uint8Array(s.length);
    for (var i = 0; i < s.length; i++) u[i] = s.charCodeAt(i);
    return u;
  }
  function nals(u) {                       /* Annex-B ⇒ NAL 列表（3/4 字节起始码都认 ✓） */
    var out = [], i = 0, at = -1;
    while (i + 3 < u.length) {
      var sc = 0;
      if (u[i] === 0 && u[i + 1] === 0) {
        if (u[i + 2] === 1) sc = 3;
        else if (u[i + 2] === 0 && i + 4 < u.length && u[i + 3] === 1) sc = 4;
      }
      if (sc) { if (at >= 0) out.push(u.subarray(at, i)); at = i + sc; i += sc; continue; }
      i++;
    }
    if (at >= 0) out.push(u.subarray(at));
    return out;
  }
  function u8() { return new Uint8Array(Array.prototype.slice.call(arguments)); }
  function u16(v) { return new Uint8Array([(v >> 8) & 0xff, v & 0xff]); }
  function u32(v) { return new Uint8Array([(v >>> 24) & 0xff, (v >>> 16) & 0xff, (v >>> 8) & 0xff, v & 0xff]); }
  function u64(v) {                        /* ⚠️ 别用位运算：JS 的位运算是 32 位的，会把大数截断 ✗ */
    var hi = Math.floor(v / 4294967296), lo = v - hi * 4294967296;
    return cat([u32(hi), u32(lo)]);
  }
  function cat(list) {
    var n = 0, i;
    for (i = 0; i < list.length; i++) n += list[i].length;
    var out = new Uint8Array(n), o = 0;
    for (i = 0; i < list.length; i++) { out.set(list[i], o); o += list[i].length; }
    return out;
  }
  function box(type, payload) {
    var b = new Uint8Array(8 + payload.length), dv = new DataView(b.buffer);
    dv.setUint32(0, b.length);
    for (var i = 0; i < 4; i++) b[4 + i] = type.charCodeAt(i);
    b.set(payload, 8);
    return b;
  }
  function fullbox(type, ver, flags, payload) {
    return box(type, cat([u8(ver, (flags >> 16) & 0xff, (flags >> 8) & 0xff, flags & 0xff), payload]));
  }
  var MATRIX = cat([u32(0x00010000), u32(0), u32(0), u32(0), u32(0x00010000), u32(0), u32(0), u32(0), u32(0x40000000)]);

  /* ── fMP4：init 段（avcC 里带着参数集 ✓）──────────────────────── */
  function initSeg() {
    var avcC = box('avcC', cat([
      u8(1, sps[1], sps[2], sps[3], 0xfc | 3, 0xe0 | 1),
      u16(sps.length), sps,
      u8(1), u16(pps.length), pps
    ]));
    var avc1 = box('avc1', cat([
      u8(0, 0, 0, 0, 0, 0), u16(1),
      u16(0), u16(0), u32(0), u32(0), u32(0),
      u16(vw), u16(vh), u32(0x00480000), u32(0x00480000),
      u32(0), u16(1), new Uint8Array(32), u16(0x0018), u16(0xffff),
      avcC
    ]));
    var stbl = box('stbl', cat([
      fullbox('stsd', 0, 0, cat([u32(1), avc1])),
      fullbox('stts', 0, 0, u32(0)),
      fullbox('stsc', 0, 0, u32(0)),
      fullbox('stsz', 0, 0, cat([u32(0), u32(0)])),
      fullbox('stco', 0, 0, u32(0))
    ]));
    var minf = box('minf', cat([
      fullbox('vmhd', 0, 1, cat([u16(0), u16(0), u16(0), u16(0)])),
      box('dinf', box('dref', cat([u32(0), u32(1), fullbox('url ', 0, 1, new Uint8Array(0))]))),
      stbl
    ]));
    var mdia = box('mdia', cat([
      fullbox('mdhd', 0, 0, cat([u32(0), u32(0), u32(1000000), u32(0), u16(0x55c4), u16(0)])),
      fullbox('hdlr', 0, 0, cat([u32(0), u32(0x76696465), u32(0), u32(0), u32(0), u8(0)])),
      minf
    ]));
    var trak = box('trak', cat([
      fullbox('tkhd', 0, 7, cat([
        u32(0), u32(0), u32(1), u32(0), u32(0), u32(0), u32(0),
        u16(0), u16(0), u16(0), u16(0), MATRIX,
        u32(vw << 16), u32(vh << 16)
      ])),
      mdia
    ]));
    var moov = box('moov', cat([
      fullbox('mvhd', 0, 0, cat([
        u32(0), u32(0), u32(1000000), u32(0), u32(0x00010000), u16(0x0100), u16(0),
        u32(0), u32(0), MATRIX, u32(0), u32(0), u32(0), u32(0), u32(0), u32(0), u32(2)
      ])),
      trak,
      /* ⚠️⚠️ **`mvex` 不能少**：没有它，这个 moov 就不算"分片 MP4" ⇒ MSE **当场拒收** ✗
       *   （🧪 2026-12-19 第一版就漏了它 ⇒ SourceBuffer 报错 ⇒ 页面自动退回 JPEG ✓ 那是这样查出来的 ✓）*/
      box('mvex', fullbox('trex', 0, 0, cat([u32(1), u32(1), u32(0), u32(0), u32(0)])))
    ]));
    var ftyp = box('ftyp', cat([u32(0x69736f6d), u32(0x200), u32(0x69736f35), u32(0x61766331), u32(0x6d703431)]));
    return cat([ftyp, moov]);
  }

  /* ── fMP4：媒体段（一帧一个样本 ✓ 每帧自带驱动时间戳 ✓）───────── */
  function mediaSeg(smp, durUs, key) {
    var trunPayload = cat([
      u32(1), u32(0),                                   /* 样本数 · data_offset（先占位，下面回填） */
      u32(durUs), u32(smp.length), u32(key ? 0x02000000 : 0x01010000)
    ]);
    var trun = fullbox('trun', 0, 0x000001 | 0x000100 | 0x000200 | 0x000400, trunPayload);
    var moof = box('moof', cat([
      fullbox('mfhd', 0, 0, u32(++seqNo)),
      box('traf', cat([
        fullbox('tfhd', 0, 0x020000, u32(1)),           /* default-base-is-moof */
        fullbox('tfdt', 1, 0, u64(lastTsUs)),
        trun
      ]))
    ]));
    /* ⚠️ data_offset = 从 **moof 起点** 到 mdat 里样本数据那一段 ⇒ moof 大小出来了才知道 ⇒ 回填 ✓
     *    trun 是 moof 里最后一个盒子 ⇒ 它的 payload 就贴在 moof 尾巴上 ✓（就 4 字节，别去数偏移 ✗）*/
    var dv = new DataView(moof.buffer, moof.byteOffset);
    dv.setUint32(moof.length - trunPayload.length + 4, moof.length + 8);
    return cat([moof, box('mdat', smp)]);
  }

  /* ── 播放那两条路 ───────────────────────────────────────────── */
  function useMjpeg(why) {
    if (mode === 'mjpeg') return;
    mode = 'mjpeg';
    if (objUrl) { try { URL.revokeObjectURL(objUrl); } catch (e) {} }
    video.style.display = 'none';
    img.style.display = 'block';
    img.src = '/cam.mjpg?token=' + encodeURIComponent(TOKEN);
    hint.innerHTML = '<span class="note">' + why + '</span>';
  }
  function mseOk(c) {
    try {
      var S = window.MediaSource || window.ManagedMediaSource;
      return !!(S && S.isTypeSupported && S.isTypeSupported('video/mp4; codecs="' + c + '"'));
    } catch (e) { return false; }
  }
  function startMse() {
    var Ctor = window.MediaSource || window.ManagedMediaSource;
    mode = 'mse';      /* ⚠️ **一进来就定**（⛔ 别等 sourceopen —— 那之前到的帧会被整段丢掉 ✗）
                          *    塞的动作交给 pushSeg：init 还没下去就先攒着 ✓ */
    try { ms = new Ctor(); } catch (e) { useMjpeg('⚠️ 建不了 MSE（' + e.message + '）⇒ 换 JPEG 那条 ✓'); return; }
    objUrl = URL.createObjectURL(ms);
    video.src = objUrl;
    video.style.display = 'block';
    img.style.display = 'none';
    /* ⭐⭐ **手机（iPhone）那条**：它给的是 `ManagedMediaSource` —— 那个 API
     *    **只在它说"可以塞了"的时候**才让 `appendBuffer` ✓（还会在后台/省电时收回 ✓）
     *    ⇒ 按它发的两个事件开关闸门；⛔ 不等它就直接塞 ⇒ 报错、黑屏 ✓
     *    ⚠️ 于是**没有 `MediaSource` 的时候**（= 手机那条）**一开始就把闸门关着** ✓ */
    if (!window.MediaSource && window.ManagedMediaSource) {
      ms.addEventListener('startstreaming', function () { streaming = true; maybeAppendInit(); });
      ms.addEventListener('endstreaming', function () { streaming = false; });
    }
    ms.addEventListener('sourceopen', function () {
      try { sb = ms.addSourceBuffer('video/mp4; codecs="' + codec + '"'); }
      catch (e) { useMjpeg('⚠️ 这个浏览器建不了 MSE 那条（' + e.message + '）⇒ 换 JPEG 那条看 ✓'); return; }
      sb.mode = 'segments';
      sb.addEventListener('updateend', onUpdateEnd);
      sb.addEventListener('error', function () {
        /* ⚠️ 把**它自己说的话**带出来（⛔ 别只说"出错了" —— 那没法查 ✓） */
        var em = (sb.error && sb.error.message) ? sb.error.message : '';
        useMjpeg('⚠️ MSE 缓冲出错' + (em ? ('：' + em) : '') +
                 ' ⇒ 换 JPEG 那条看 ✓（要查就打开控制台看这条）');
      });
      maybeAppendInit();
    });
    ms.addEventListener('error', function () { useMjpeg('⚠️ MSE 出错了 ⇒ 换 JPEG 那条看 ✓'); });
  }
  /* ⚠️ 手机（只有 ManagedMediaSource 的那种）**一开始闸门是关的** —— 等它自己说"可以塞了" ✓ */
  var streaming = !(window.ManagedMediaSource && !window.MediaSource);
  function maybeAppendInit() {              /* ⚠️ 手机上（ManagedMediaSource）要等它说"可以塞了" ✓ */
    if (!sb || initDone || !streaming) return;
    try {
      var ini = initSeg();
      dbgDump('init', ini);
      sb.appendBuffer(ini);
      initDone = true;
    } catch (e) { useMjpeg('⚠️ 塞 init 段失败（' + e.message + '）⇒ 换 JPEG 那条看 ✓'); }
  }
  /* ⭐ 调试用（只在 `?dbg=1` 时开 ✓）：把**封出来的字节**挂到页面上 ⇒ 拿出来用独立工具验 ✓
   *   ⛔ 平时一个字节都不加（免得页面上多出看不见的东西 ✓）*/
  var dbgOn = location.search.indexOf('dbg=1') >= 0, dbgN = 0, dbgText = '';
  function b64(u) {
    var s = '';
    for (var i = 0; i < u.length; i++) s += String.fromCharCode(u[i]);
    return btoa(s);
  }
  function dbgDump(tag, u) {
    if (!dbgOn || dbgN > 2) return;
    dbgN++;
    dbgText += tag + ' ' + u.length + ' ' + b64(u) + '\n';
    var el = document.getElementById('dbg');
    if (el) el.textContent = dbgText;
  }
  function onUpdateEnd() {
    try {
      if (sb.buffered.length && video.currentTime > 12) {
        var s0 = sb.buffered.start(0), cut = video.currentTime - 6;
        if (cut > s0 + 1 && !sb.updating) sb.remove(s0, cut);     /* 只留最近 ~10 秒 ⇒ 租约再长也不吃内存 ✓ */
      }
    } catch (e) {}
    while (pending.length && !sb.updating) {
      var s = pending.shift();
      try { sb.appendBuffer(s); } catch (e) { break; }
    }
    try {                                   /* 落在直播沿上（落后太多就追一下 ✓） */
      if (sb.buffered.length) {
        var end = sb.buffered.end(sb.buffered.length - 1);
        if (end - video.currentTime > 1.5) video.currentTime = end - 0.2;
      }
    } catch (e) {}
  }
  function pushSeg(seg) {
    if (mode !== 'mse') return;
    if (!initDone || !sb || sb.updating) { pending.push(seg); return; }
    try { sb.appendBuffer(seg); } catch (e) { pending.push(seg); }
  }

  /* ── 从 SPS 里读宽高（⛔ 不写死 640×368 —— 换个尺寸又错一次 ✗）──
   *   ⚠️⚠️ 按 H.264 的 **seq_parameter_set_rbsp 语法顺序**一位一位读（见规格 7.3.2.1.1 ✓）——
   *      🧪 2026-12-19 第一版两处写错（**从第 5 字节起算**（该从第 4 起：NAL头1+profile1+compat1+level1 ✓）
   *      而且字段顺序是**猜的**）⇒ 读出 0×0 ⇒ init 里 avc1 声明成 0×0 ⇒ MSE **当场拒收** ✗
   *      （症状就是：结构全对、ffprobe 也能走盒子，但 SourceBuffer 一声不吭地报错 ✓）*/
  function sizeFromSPS(s) {
    var bits = [], i, j;
    for (i = 4; i < s.length; i++) for (j = 7; j >= 0; j--) bits.push((s[i] >> j) & 1);
    var pos = 0;
    function u(n) { var v = 0, k; for (k = 0; k < n; k++) { v = v * 2 + (bits[pos] || 0); pos++; } return v; }
    function ue() {
      var z = 0;
      while (pos < bits.length && bits[pos] === 0) { z++; pos++; }
      pos++;
      return Math.pow(2, z) - 1 + u(z);
    }
    function se() { var v = ue(); return (v & 1) ? (v + 1) / 2 : -(v / 2); }
    var profile = s[1];
    ue();                                            /* seq_parameter_set_id */
    if ([100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135].indexOf(profile) >= 0) {
      var chroma = ue();
      if (chroma === 3) u(1);
      ue(); ue(); u(1); u(1);                        /* 位深 · qpprime · 缩放矩阵开关（baseline 走不到 ✓）
                                                      * ⚠️ 开关为真时后面还有一长串缩放列表 —— 那种情况这里读不准，
                                                      *    由下面那条"解出来像不像"兜住（宁可换 JPEG，⛔ 不硬塞）✓ */
    }
    ue();                                            /* log2_max_frame_num_minus4 */
    var poc = ue();
    if (poc === 0) ue();
    else if (poc === 1) {
      u(1); se(); se();
      var n = ue();
      for (i = 0; i < n && i < 32; i++) se();
    }
    ue();                                            /* max_num_ref_frames */
    u(1);                                            /* gaps_in_frame_num */
    var wMbs = ue() + 1, hMap = ue() + 1;
    var frameOnly = u(1);
    if (!frameOnly) u(1);
    u(1);                                            /* direct_8x8_inference */
    var cropFlag = u(1), cl = 0, cr = 0, ct = 0, cb = 0;
    if (cropFlag) { cl = ue(); cr = ue(); ct = ue(); cb = ue(); }
    var w = wMbs * 16 - (cl + cr) * 2;
    var h = hMap * 16 * (2 - frameOnly) - (ct + cb) * 2 * (2 - frameOnly);
    return (w > 0 && w < 8192 && h > 0 && h < 8192) ? [w, h] : [0, 0];
  }

  /* ── 一个包 ⇒ 挑参数集 / 封样本 / 塞进去 ─────────────────────── */
  function feed(data, tsUs) {
    var list = nals(data), keep = [], s = null, p = null, key = false, i;
    for (i = 0; i < list.length; i++) {
      var tp = list[i][0] & 0x1f;
      if (tp === 7) { s = list[i]; continue; }     /* SPS ⇒ avcC */
      if (tp === 8) { p = list[i]; continue; }     /* PPS ⇒ avcC */
      if (tp === 5) key = true;
      keep.push(list[i]);
    }
    if (s && p) {                                  /* ⭐ 每个 IDR 包都有 ⇒ 随时能建 init ✓ */
      sps = s; pps = p;
      if (!codec) {
        codec = 'avc1.' + [s[1], s[2], s[3]].map(function (x) {
          return ('0' + x.toString(16)).slice(-2).toUpperCase();
        }).join('');
      }
      if (!vw) { var wh = sizeFromSPS(s); vw = wh[0]; vh = wh[1]; }
      if (!mode) {
        if (!mseOk(codec)) {
          useMjpeg('⚠️ 这个浏览器不支持 MSE 那条（' + codec + '）⇒ **自动换 JPEG 那条**：' +
                   '它就是个 &lt;img&gt;、任何浏览器都能显示 ✓（要 30fps 就用 Chrome / Edge 开）');
          return;
        }
        startMse();
      } else if (mode === 'mse') {
        maybeAppendInit();
      }
    }
    if (mode !== 'mse' || !keep.length) return;

    var n = 0;
    for (i = 0; i < keep.length; i++) n += 4 + keep[i].length;
    var smp = new Uint8Array(n), o = 0;
    for (i = 0; i < keep.length; i++) {
      var L = keep[i].length;
      smp[o] = (L >>> 24) & 0xff; smp[o + 1] = (L >>> 16) & 0xff;
      smp[o + 2] = (L >>> 8) & 0xff; smp[o + 3] = L & 0xff;
      smp.set(keep[i], o + 4); o += 4 + L;
    }
    var dur = 33333;
    if (lastTsUs && tsUs > lastTsUs) dur = tsUs - lastTsUs;
    if (dur <= 0 || dur > 500000) { if (tsUs < lastTsUs) tsBack++; dur = 33333; }
    lastTsUs = tsUs;
    var seg = mediaSeg(smp, dur, key);
    dbgDump(key ? 'key' : 'delta', seg);
    pushSeg(seg);
    frames++;
  }

  /* ── 收包的环（还是轮询 /api/h264 ✓ 形状没变）────────────────── */
  var t0 = 0, lastT = 0, lastF = 0;
  function poll() {
    fetch('/api/h264?since=' + since + '&token=' + encodeURIComponent(TOKEN), { cache: 'no-store' })
      .then(function (r) {
        if (r.status === 401) { hint.textContent = '⚠️ 401 —— 看一眼登录 / token ✓'; return null; }
        return r.text();
      })
      .then(function (t) {
        if (t === null) return;
        var lines = t.split('\n'), i = 0, last = since, live = false;
        while (i < lines.length) {
          var l = lines[i++];
          if (l.indexOf('LIVE ') === 0) live = (l.slice(5).trim() === '1');
          else if (l.indexOf('LAST ') === 0) last = parseInt(l.slice(5), 10) || last;
          else if (l.indexOf('C ') === 0) {
            var f = l.split(' '), tsUs = parseInt(f[3], 10) || 0;
            var data = b64bytes(lines[i++]);
            pkts++;
            feed(data, tsUs);
          }
        }
        since = last + 1;
        if (live && !t0) { t0 = Date.now(); lastT = t0; lastF = frames; }
        if (!live) { frames = 0; pkts = 0; t0 = 0; lastT = 0; }
        statusLine(live);
      })
      .catch(function (e) { hint.textContent = '⚠️ 取流失败：' + e.message; })
      .then(function () { setTimeout(poll, 100); });
  }

  /* ── 状态行：⛔ 页面卡住时必须说清"我到底收到了什么" ✓ ─────────── */
  function statusLine(live) {
    var now = Date.now(), fps = '0';
    if (t0 && frames) fps = (frames / ((now - t0) / 1000)).toFixed(1);
    st.textContent = (frames
        ? ('✅ 在播 · ' + fps + ' 帧/秒')
        : (live ? '⏳ 在流里，但还没解出帧' : '⏸ 没在流 —— 去面板按「看一会儿」✓'))
      + ' · LIVE=' + (live ? 1 : 0) + ' · 收包 ' + pkts + ' · 帧 ' + frames
      + ' · 走的 ' + (mode === 'mse' ? 'MSE（fMP4）' : (mode === 'mjpeg' ? 'JPEG（<img>）' : '（还没定）'))
      + (codec ? (' · ' + codec) : '')
      + (tsBack ? (' · ⚠️ 时间戳倒退 ' + tsBack + ' 次（按 33 ms 兜的）') : '');
    void lastT; void lastF;
  }

  video.addEventListener('error', function () {
    if (mode === 'mse') useMjpeg('⚠️ 播放器报错 ⇒ 换 JPEG 那条看 ✓');
  });
  if (window.ManagedMediaSource) {          /* 手机（iPhone）那条：它说能塞了才塞 ✓ */
    ms = null;
  }

  if (window.RS_FORCE_MJPEG) {
    /* ?play=mjpeg —— 页面参数**强制**走 JPEG 那条（有人就是想要它 ✓）*/
    useMjpeg('（这个页面是 <b>?play=mjpeg</b> ⇒ 强制走 JPEG 那条）它是 &lt;img&gt;、' +
             '任何浏览器都能显示 ✓ —— 要 30fps 就把地址里的 <code>?play=mjpeg</code> 去掉 ✓');
    poll();
    return;
  }
  if (!window.MediaSource && !window.ManagedMediaSource) {
    useMjpeg('⚠️ 这个浏览器没有 MSE（MediaSource）⇒ **自动换 JPEG 那条**（它就是 &lt;img&gt;，' +
             '任何浏览器都能显示 ✓）—— 要 30fps 就用 Chrome / Edge 开 ✓');
  }
  poll();
})();
