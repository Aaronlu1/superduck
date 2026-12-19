//! `camcap` —— **在一台进程里**把"一串 NV12 帧"变成三样东西：
//!
//! ```text
//!   stdin（NV12 帧流，来自 v4l2-ctl --stream-to=-）
//!     │
//!     ├─→ ①「最新的一帧」原始 NV12  → $OUT      （给算法那条 + 面板那条）
//!     ├─→ ②「最新的一帧」灰度 JPEG → $JPG      （给「人看」那条）
//!     └─→ ③ 一行状态（含**单调时基**的 frame_ts_us）→ $STATUS
//! ```
//!
//! ── ⭐⭐ 为什么要有它（🧪 2026-12-13 量出来的）────────────────────────
//!   「人看」那条路的**瓶颈不是编码，是【每帧起进程】**：
//!   `sed` / `dd` / `camjpeg` 一次次 fork+exec+动态链接，一拍的活 **~100 ms** ✗
//!   ⇒ 把**抓帧发布、编码、算亮度**全收进**一个进程** ⇒ 每帧只剩**纯计算**（编码 ~4–15 ms ✓）
//!
//! ── ⚠️ 它【不管设备】────────────────────────────────────────────
//!   `/dev/video0` 由上游 `v4l2-ctl` 拿着（它长命地流到 stdout ✓）。
//!   ⇒ 好处有两个：**免了 V4L2 那堆 ioctl/struct 的 ABI 风险** ✓
//!     而且它**能在宿主机上测**（喂它一个录下来的流就行 ✓✓）
//!
//! ── 用法 ────────────────────────────────────────────────────────
//! ```text
//!   camcap <w> <h> <out.nv12> <out.jpg> <status.txt> <scale> <jpg_max_hz> <quality>
//!          [ts_file] [--tee-cmd <命令>]
//! ```
//! ⚠️ `jpg_max_hz`：**出图的最高频率**（人看那条要的）—— 比它快的帧只更新 raw、不编码 ✓
//! ⭐ `ts_file`（可选）= 上游 `v4l2-ctl --verbose` 那份 —— **给了才写 `frame_ts_us`**，
//!    而且用的是**驱动**的时间戳（见 `ts_of` 那段：⛔ 不能用"我读到的时刻"顶替它）
//! ⭐ `--tee-cmd`（可选）= ④ 再把**同一份帧**分一路给别的进程（🧪 现在用来喂 `camh264`）
//!    ⚠️ 写它的是**单槽信箱 + 一个写线程**（见 `tee_writer`）—— ⛔ **不在主循环里直写**：
//!       🧪 直写会被慢消费者回压，把主循环拖慢 **15 倍** ✗

use robot_core::jpeg;
use std::io::{Read, Write};   // ⚠️ `Write` 是给 `--tee-cmd` 那路用的（⛔ 少了它 `write_all` 报 E0599 ✓）
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// ⭐ `EPOCHREALTIME` 那一套在 Rust 里没有 ⇒ 用 core 那把**单调尺子**（和 IMU 同一把 ✓）
fn mono_us() -> u64 {
    // 🔁 同 `robot_device::clock`：`Instant`（单调）+ 启动时和 `/proc/uptime` 对一次表
    //    ⚠️ 这里**故意不依赖 device 层**（那是设备层，这个工具是纯软件 ✓）
    static BASE: std::sync::OnceLock<(Instant, u64)> = std::sync::OnceLock::new();
    let (t0, up0) = BASE.get_or_init(|| {
        let up = std::fs::read_to_string("/proc/uptime")
            .ok()
            .and_then(|s| s.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()))
            .unwrap_or(0.0);
        (Instant::now(), (up * 1_000_000.0) as u64)
    });
    up0 + t0.elapsed().as_micros() as u64
}

/// 原子落盘（读者永远看不到写了一半的 ✓ —— 同 `put()` 那条规矩）
fn put(path: &str, bytes: &[u8]) {
    let tmp = format!("{path}.tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

/// 一帧的亮度统计（**全帧**，不是抽样 —— 在进程里过一遍 30 万字节只要 ~0.3 ms ✓）
/// ⚠️ 和 `camd` 那边旧的 `scan_y`（`dd|od|awk`，🧪 79 ms ✗）**同一个口径**：均值/方差
fn stats(y: &[u8]) -> (f64, f64) {
    if y.is_empty() {
        return (0.0, 0.0);
    }
    let n = y.len() as f64;
    let mut s = 0f64;
    let mut q = 0f64;
    for &v in y {
        let f = v as f64;
        s += f;
        q += f * f;
    }
    let m = s / n;
    (m, q / n - m * m)
}

/// 把 NV12 的 Y 平面按 `scale` 取平均降采样（⛔ 不是抽点 —— 抽点会起摩尔纹 ✗）
fn downscale(y: &[u8], w: usize, h: usize, scale: usize) -> (Vec<u8>, usize, usize) {
    if scale <= 1 {
        return (y.to_vec(), w, h);
    }
    let (ow, oh) = (w.div_ceil(scale), h.div_ceil(scale));
    let mut out = vec![0u8; ow * oh];
    for oy in 0..oh {
        for ox in 0..ow {
            let (mut s, mut n) = (0u32, 0u32);
            for dy in 0..scale {
                for dx in 0..scale {
                    let sy = (oy * scale + dy).min(h - 1);
                    let sx = (ox * scale + dx).min(w - 1);
                    s += y[sy * w + sx] as u32;
                    n += 1;
                }
            }
            out[oy * ow + ox] = (s / n) as u8;
        }
    }
    (out, ow, oh)
}

/// ⭐ 取【第 seq 帧】的**驱动时间戳**（µs · 单调时基）—— 从上游 `v4l2-ctl --verbose` 那份里找。
///
/// ⚠️⚠️ **为什么非得走这条（⛔ 别图省事用"我读到的时刻"）**：
///     `camd` 写进 `status.txt` 的 `frame_ts_us` 是**驱动给的**帧时间戳
///     （`ts-src-eof` = 那一帧**结束**的时刻 · 和 `/proc/uptime` 同一把尺子）。
///     camcap 自己的 `mono_us()` 是"**我读到它的时刻**"，两者差着管道延迟 ⇒
///     **同一个键就成了另一个量** ✗（对"帧 ↔ IMU 对齐"是有意义的：IMU 200 Hz ⇒ 一格 5 ms）。
/// ⭐ 取不到 ⇒ `None` ⇒ **这一行就不写 `frame_ts_us`**（同 `camd` 的 `frame_ts_of`：⛔ 不编一个数）
///
/// ⚠️ 只读文件**末尾那一截**：要找的那一帧就在末尾附近（`v4l2-ctl` 是**先打这一行、
///    再把帧写进管道**）⇒ 每个出图周期只花一次小读 ✓
///    ⛔ 别每次把整个文件读一遍 —— 租约最长 600 秒，那份能长到 ~1 MB ✗
/// ⚠️⚠️ **完整性检查**：末尾那行可能是**写了一半**的 ⇒
///    少一截就可能把 `833425.778114` 读成 `833425.77`（**数变了个样、而且不报错** ✗）
///    ⇒ 要求这行**以 `(ts-monotonic, ts-src-eof)` 收尾**才认它 ✓
///    （🧪 2026-13 板上实测：那份里**每一行**都带这一截 ✓）
///    （⚠️ 如果哪天 `v4l2-ctl` 换了输出格式 ⇒ 我们只是**不写这个键**（可见、可查），
///      而不是写一个悄悄错的数 ✓）
fn ts_of(ts_file: &str, seq: u64) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    if ts_file.is_empty() {
        return None;
    }
    let mut f = std::fs::File::open(ts_file).ok()?;
    let len = f.metadata().ok()?.len();
    const TAIL: u64 = 8192;
    let skip = len.saturating_sub(TAIL);
    if skip > 0 {
        f.seek(SeekFrom::Start(skip)).ok()?;
    }
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    // ⚠️ 从中间截断时，第一行是**半行** ⇒ 丢掉它（⛔ 别拿半行去解）
    let body = if skip > 0 {
        match s.find('\n') {
            Some(i) => &s[i + 1..],
            None => return None,
        }
    } else {
        s.as_str()
    };
    // 那行长这样（`camd` 那边也是这么解出来的）：
    //   cap dqbuf: 0 seq: 1 bytesused: 460800 ts: 751277.254099 field: Any (ts-monotonic, ts-src-eof)
    // 🗒️ 板上那份（2026-13 实测）长这样 —— ⚠️ 和 camd 注释里那份**单帧**样本**不一样**：
    //   cap dqbuf: 1 seq:      2 bytesused: 460800 ts: 833425.778114 delta: 47.229 ms fps: 21.16 field: Any (ts-monotonic, ts-src-eof)
    //   ⭐ 三处要留意：
    //     ① `seq:` 后面有**多个空格** ⇒ 按词切开取（⛔ 别按位置切）
    //     ② **第 2 帧往后**多出 `delta:` 和 `fps:` 两个字段 ⇒ ⛔ **不能要求 `ts:` 后面紧跟 `field:`**
    //        （🔁 我上一版就是那么写的 ⇒ **板上 80 行一帧都没取到** ✗，
    //          而宿主机测是绿的 —— 因为宿主机那份是照 camd 注释里的**单帧**样本造的 ✗
    //          ⇒ 教训：**格式的判据要照【真机上实际那份】定，⛔ 别照注释/文档里的样本** ✓）
    //     ③ 收尾那两截 `(ts-monotonic, ts-src-eof)` 每行都一样 ⇒ 拿它当"这行写完了吗" ✓
    for line in body.lines().rev() {
        if !line.trim_end().ends_with("(ts-monotonic, ts-src-eof)") {
            continue;   // 半行（还在写 / 被截断）⇒ 跳过它，⛔ 不拿半行去解
        }
        let t: Vec<&str> = line.split_whitespace().collect();
        let mut hit = false;
        let (mut i, mut out) = (0usize, None);
        while i < t.len() {
            if t[i] == "seq:" {
                hit = t.get(i + 1).and_then(|x| x.parse::<u64>().ok()) == Some(seq);
            } else if hit && t[i] == "ts:" {
                if let Some(v) = t.get(i + 1).and_then(|x| x.parse::<f64>().ok()) {
                    if v > 0.0 {
                        out = Some((v * 1_000_000.0) as u64);
                    }
                }
                break;
            }
            i += 1;
        }
        if out.is_some() {
            return out;
        }
    }
    None
}

extern "C" {
    fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    /// ⭐ 收工兜底用（见 `stop_tee`）：掐掉 tee 那个子进程
    fn kill(pid: i32, sig: i32) -> i32;
}
const SIGTERM: i32 = 15;
const SIGINT: i32 = 2;

/// ⭐⭐ `--tee-cmd` 那一路的**信箱**（主循环放、写线程取）—— 见 `tee_writer` 那段为什么这么写
struct TeeSlot {
    slot: std::sync::Mutex<Option<Vec<u8>>>,
    wake: std::sync::Condvar,
    /// 后面不会再有新帧了（收工）· 或那一路已经断了 ⇒ 两边都据此收手 ✓
    closed: AtomicBool,
    /// 真写进去的帧数 / 被新帧盖掉的帧数（= 丢帧）—— 都打进状态行 ✓ 不静默 ✗
    sent: std::sync::atomic::AtomicU64,
    drop: std::sync::atomic::AtomicU64,
    /// tee 那个子进程的 pid（收工兜底要掐它 —— ⛔ 光靠 join 会永远等下去 ✗）
    pid: std::sync::atomic::AtomicI32,
}

/// ⭐⭐ tee 那一路的**写线程**：只干一件事 —— 把信箱里**最新那一帧**写进它的 stdin。
///
/// ⚠️⚠️ **为什么非得单独一个线程**（🧪 2026-12-18 宿主机 A/B 量的，见
///    `cache/_scratch/host-test-tee-pressure.sh`）：在主循环里直写 = 管道满了就**回压** ——
///    同一段 600 帧：不带 tee 墙钟 **140 ms** · 慢消费者（先睡 2 秒）⇒ **2175 ms** ✗
///    而且 camcap 自报 **0.5 帧/秒**（**慢 15 倍** ✗）—— ⭐ 租约里 11–15 fps（单独跑 20.2）就是它 ✓
/// ⭐ 所以：主循环只**放**（放不进去就盖掉旧的 ⇒ 当场 O(1) ✓）、线程负责**写**。
/// ⭐ 丢帧**不静默**：盖掉几帧 ≈ `drop` 那个数 ⇒ 收工时印出来、也进状态行 ✓
/// ⭐ 收工（`closed`）：先把手上那帧写完 ⇒ **关掉 stdin** ⇒ 它读到 EOF **自己退** ✓
///    ⚠️ 它要是不退（比如它压根不读 stdin）⇒ **最多等 2 秒就掐** ✓（⛔ 不留残留）
///    （🧪 这就是"事件优先、超时兜底"：事件 = 它退了 · 兜底 = 2 秒到点掐 ✓）
fn tee_writer(
    mut child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    s: Arc<TeeSlot>,
) {
    let mut w = match stdin {
        Some(w) => w,
        None => {
            s.closed.store(true, Ordering::SeqCst);
            return;
        }
    };
    loop {
        let frame = {
            let mut g = s.slot.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(f) = g.take() {
                    break Some(f);
                }
                if s.closed.load(Ordering::SeqCst) {
                    break None; // 主循环说：没有新帧了 ⇒ 收工
                }
                g = s.wake.wait(g).unwrap_or_else(|e| e.into_inner());
            }
        };
        let f = match frame {
            Some(f) => f,
            None => break,
        };
        if w.write_all(&f).is_err() {
            // ⚠️ 只说知道的事实：写不进去了（它退了/管子断了）—— ⛔ 不猜为什么 ✓
            eprintln!("⚠️ tee 那条断了（它退了？）⇒ 后面不再喂它 ✓（原来那三样照旧）");
            break;
        }
        s.sent.fetch_add(1, Ordering::SeqCst);
    }
    drop(w); // ⇒ 它读到 EOF
    s.closed.store(true, Ordering::SeqCst);
    let mut waited = 0u32;
    while waited < 2000 {
        match child.try_wait() {
            Ok(Some(_)) => {
                eprintln!(
                    "⭐ tee 那一路收工：写进去 {} 帧 · 盖掉（=丢）{} 帧",
                    s.sent.load(Ordering::SeqCst),
                    s.drop.load(Ordering::SeqCst)
                );
                return;
            }
            Ok(None) => {}
            Err(_) => break,
        }
        std::thread::sleep(Duration::from_millis(20));
        waited += 20;
    }
    eprintln!("⚠️ tee 那个进程 2 秒还没退 ⇒ 掐掉它（⛔ 不留残留）");
    let _ = child.kill();
    let _ = child.wait();
}

/// ⭐ 收工：告诉写线程"没有新帧了"、把它等回来（⛔ **不留残留进程** —— camcap 的判据之一 ✓）
fn stop_tee(tee: &mut Option<Arc<TeeSlot>>, handle: &mut Option<std::thread::JoinHandle<()>>) {
    let s = match tee.take() {
        Some(s) => s,
        None => return,
    };
    s.closed.store(true, Ordering::SeqCst);
    s.wake.notify_all();
    let h = match handle.take() {
        Some(h) => h,
        None => return,
    };
    // ⭐ 事件优先：正常收工几十毫秒就完了（它写完手上那帧、关了 stdin、那个进程自己退 ✓）
    let mut waited = 0u32;
    while !h.is_finished() && waited < 1000 {
        std::thread::sleep(Duration::from_millis(20));
        waited += 20;
    }
    if !h.is_finished() {
        // ⚠️ 它还堵在 `write_all` 里（消费者不读了 ⇒ 管子满着）——
        //    这时**不能就这么 join**（那会一直等下去 ✗）⇒ 掐掉那个子进程：
        //    读端一没，那笔写当场 EPIPE ⇒ 线程自己出来 ✓
        eprintln!("⚠️ tee 那一路收工时还堵着（消费者不读了）⇒ 掐掉它 ✓");
        let pid = s.pid.load(Ordering::SeqCst);
        if pid > 0 {
            unsafe {
                kill(pid, SIGTERM);
            }
        }
    }
    let _ = h.join();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 9 {
        eprintln!("用法：camcap <w> <h> <out.nv12> <out.jpg> <status.txt> <scale> <jpg_max_hz> <quality> [ts_file] [--tee-cmd <命令>]");
        std::process::exit(2);
    }
    let w: usize = a[1].parse().unwrap_or_else(|_| { eprintln!("w 得是个整数"); std::process::exit(2) });
    let h: usize = a[2].parse().unwrap_or_else(|_| { eprintln!("h 得是个整数"); std::process::exit(2) });
    let (out, jpg, status) = (a[3].clone(), a[4].clone(), a[5].clone());
    let scale: usize = a[6].parse().unwrap_or(1).max(1);
    // ⚠️ `parse::<f64>()` 要**显式标类型** —— 后面跟着 `.max()` 时推不出来 ✗（同 camjpeg 那次）
    let jpg_max_hz: f64 = a[7].parse::<f64>().unwrap_or(15.0).max(0.1);
    let quality: u8 = a[8].parse().unwrap_or(75).clamp(1, 100);
    // ⭐ 可选第 9 个：上游那份 `v4l2-ctl --verbose`（给了才写 frame_ts_us）
    //   ⚠️ 它**只有不是选项**的时候才算 ts_file（🧪 同 camh264 那次：`--xxx` 被当成位置参数 ✗）
    let ts_file = match a.get(9) {
        Some(s) if !s.starts_with("--") => s.clone(),
        _ => String::new(),
    };
    // ⭐⭐ 可选：`--tee-cmd <命令>` —— 把**同一份帧**再喂一路给别的进程（[D-054] · VPU 编 H.264）
    //   ⚠️ 为什么挂在这儿（而不是 camd 那边用 `tee`）：
    //      **相机的读者只有一个**（这条管线的上游 ✓）⇒ 进程的生死**归 camcap 管** ✓
    //      ⇒ 收工时**不会留孤儿** ✓（`tee` 的第二个出口死了没人收 ✗ 那是另一个坑）
    //   ⭐ 而它是**可选**的 ⇒ camcap 照旧「零依赖 + 能在宿主机上测」✓（⛔ 铁律，见文件头）
    let mut tee_cmd: Option<String> = None;
    {
        let mut i = if ts_file.is_empty() { 9 } else { 10 };
        while i < a.len() {
            match a[i].as_str() {
                "--tee-cmd" if i + 1 < a.len() => {
                    tee_cmd = Some(a[i + 1].clone());
                    i += 2;
                }
                x => {
                    eprintln!("⚠️ 不认的参数：{x}");
                    std::process::exit(2);
                }
            }
        }
    }
    // ⭐⭐ 那一路**不能阻塞在主循环里**（🧪 2026-12-18 量的：慢消费者会把 camcap 拖慢 **15 倍** ✗
    //     —— 租约里 11–15 fps 就是这么来的 ✓）⇒ 换成 ⭐ **"最新一帧"信箱**：
    //     · 一个线程专门写它的 stdin ✓（主循环只管**放** ✓，见 `tee_writer`）
    //     · 一个**单槽**（不是队列）—— 满了就**用新的盖掉旧的** ✓
    //       ⭐ 理由：**流要的是"新"，⛔ 不是"一帧不漏"**（盖掉的算丢帧、**打进状态行** ✓ 不静默 ✗）
    let mut tee: Option<Arc<TeeSlot>> = None;
    let mut tee_handle: Option<std::thread::JoinHandle<()>> = None;
    if let Some(cmd) = tee_cmd.as_deref() {
        match std::process::Command::new("sh")
            .arg("-c")
            .arg(cmd)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
        {
            Ok(mut c) => {
                let s = Arc::new(TeeSlot {
                    slot: std::sync::Mutex::new(None),
                    wake: std::sync::Condvar::new(),
                    closed: AtomicBool::new(false),
                    sent: std::sync::atomic::AtomicU64::new(0),
                    drop: std::sync::atomic::AtomicU64::new(0),
                    pid: std::sync::atomic::AtomicI32::new(c.id() as i32),
                });
                let si = c.stdin.take();
                let s2 = Arc::clone(&s);
                tee_handle = Some(std::thread::spawn(move || tee_writer(c, si, s2)));
                eprintln!(
                    "    ⭐ tee：{cmd}（同一份帧分给它一路 ✓ 走【单槽信箱】：它慢就盖掉旧的、⛔ 拖不住主循环 ✓）"
                );
                tee = Some(s);
            }
            Err(e) => eprintln!("⚠️ tee 起不来（{e}）⇒ 只走原来那三样 ✓"),
        }
    }

    let frame_bytes = w * h * 3 / 2; // NV12 = Y + 交错的 UV
    if frame_bytes == 0 {
        eprintln!("w/h 不能是 0");
        std::process::exit(2);
    }

    // ⭐ 收工要**干净**：SIGTERM/SIGINT 只置个旗子，让这一圈自己收尾（不然可能留下半张图 ✗）
    //    ⚠️ Rust 无依赖 ⇒ 用 `extern "C"` 接 `signal`（C 库本来就链着 ✓ · 声明在文件上头 ✓）
    static STOP: AtomicBool = AtomicBool::new(false);
    extern "C" fn on_sig(_: i32) {
        STOP.store(true, Ordering::SeqCst);
    }
    unsafe {
        signal(SIGTERM, on_sig);
        signal(SIGINT, on_sig);
    }
    let stop = Arc::new(());
    let _ = &stop;

    let mut stdin = std::io::stdin().lock();
    let mut buf = vec![0u8; frame_bytes];
    let mut frames: u64 = 0;
    let mut jpgs: u64 = 0;
    // ⭐ 上一次报帧率时的累计值（⛔ 别拿累计数去除"这一秒" —— 那是假的，见下面那段）
    let mut frames_last: u64 = 0;
    let mut t_start = Instant::now();
    let mut last_jpg = Instant::now() - Duration::from_secs(3600);
    let mut jpg_gap = Duration::from_secs_f64(1.0 / jpg_max_hz);

    // ⭐ 逐帧：**读满一帧**（⛔ 不假设 read 一次就能拿满 —— 管道会切碎 ✓）
    while !STOP.load(Ordering::SeqCst) {
        // ⚠️⚠️ **一次 `read` 拿不满一帧** —— 管道/文件都会"够多少给多少" ✗
        //    🧪 第一版把"短读"当成流断了 ⇒ **只处理了第一帧就退出** ✗（宿主机那条测试当场抓到 ✓）
        //    ⇒ 只要还读到东西就**接着读**；**只有 0 字节才是 EOF** ✓
        let mut got = 0;
        let mut eof = false;
        while got < frame_bytes {
            match stdin.read(&mut buf[got..]) {
                Ok(0) => {
                    eof = true;
                    break;
                }
                Ok(n) => got += n,
                Err(e) => {
                    eprintln!("读 stdin 出错：{e}");
                    stop_tee(&mut tee, &mut tee_handle);
                    return;
                }
            }
        }
        if got == 0 && eof {
            // 上游收工了（干净的 EOF）✓
            eprintln!("上游 EOF：一共过了 {frames} 帧、出了 {jpgs} 张图");
            stop_tee(&mut tee, &mut tee_handle);
            return;
        }
        if got < frame_bytes {
            // 末尾那一截不满一帧（上游被掐断）⇒ 就此打住，⛔ 不拿它当一帧
            eprintln!("最后一帧只到了 {got}/{frame_bytes} 字节（上游截断了）—— 就此打住");
            break;
        }
        frames += 1;

        // ⭐⭐ 分给它一路（同一份帧 ✓）—— ⭐ 主循环**只信箱里一放就走**（⛔ 不在这儿写它：
        //    它慢/不读都拖不住我们 ✓）；⭐ 它断了（写线程自己退了）⇒ 不再放（状态行看得见 ✓）
        if let Some(s) = tee.as_ref() {
            if !s.closed.load(Ordering::SeqCst) {
                let mut g = s.slot.lock().unwrap_or_else(|e| e.into_inner());
                match g.as_mut() {
                    // 上一帧还没被取走 ⇒ 用新的**盖掉**它（⭐ 这一帧算丢 ✓ 记进 tee_drop）
                    //    ⚠️ 盖进那个旧 Vec（`clear` + `extend`）⇒ 稳态下**不重新分配** ✓
                    Some(old) => {
                        old.clear();
                        old.extend_from_slice(&buf);
                        s.drop.fetch_add(1, Ordering::SeqCst);
                    }
                    None => *g = Some(buf.to_vec()),
                }
                drop(g);
                s.wake.notify_one();
            }
        }

        let y = &buf[..w * h];

        // ① 最新一帧（整个 NV12 ✓）—— 给算法那条 / 面板那条
        put(&out, &buf);

        // ② 到点了才编 JPEG —— ⭐「人看」那条的成品
        if last_jpg.elapsed() >= jpg_gap {
            let (small, ow, oh) = downscale(y, w, h, scale);
            let t0 = Instant::now();
            let bytes = jpeg::encode_gray(&small, ow, oh, quality);
            let jpg_us = t0.elapsed().as_micros();
            put(&jpg, &bytes);
            let (mean, var) = stats(y); // ⭐ 全帧算 —— 在进程里只要 ~0.3 ms ✓
            jpgs += 1;
            last_jpg = Instant::now();
            // ③ 状态：**键和 camd 那边一模一样**（webd / verify-card 都照旧能读 ✓）
            //    ⚠️⚠️ 三条是**照着读者那一侧核出来的**（⛔ 别凭感觉写）：
            //      · `state=` **不能缺** —— webd 的解析器见不到它就**整行判 None**
            //        ⇒ 面板显示「无数据」而且**不取图** ✗（services/webd/src/panels.rs）
            //      · 长度那个键叫 **`bytes`**（⛔ 不是 `nv12_bytes` —— 面板不认那个名字）
            //      · `cam_cap=camcap` = **"这行是谁写的"** 那块牌子（同 `scan=` / `cpu_src` 那条纪律）
            let ts_key = match ts_of(&ts_file, frames) {
                Some(fts) => format!(" frame_ts_us={fts}"),
                None => {
                    eprintln!("第 {frames} 帧的驱动时间戳没取到 —— 这一行的 frame_ts_us 就不写了");
                    String::new()
                }
            };
            // ⭐ tee 那一路的账（**只有配了 tee 才写这几个键** —— 没配就照旧、⛔ 不动别人的判据 ✓）
            //    ⭐ `tee_alive=0` = 写线程已经退了（那条断了）—— ⛔ 不让"sent 不涨"这种要靠猜的读法 ✗
            let tee_key = match tee.as_ref() {
                Some(s) => format!(
                    " tee_sent={} tee_drop={} tee_alive={}",
                    s.sent.load(Ordering::SeqCst),
                    s.drop.load(Ordering::SeqCst),
                    if s.closed.load(Ordering::SeqCst) { 0 } else { 1 }
                ),
                None => String::new(),
            };
            let line = format!(
                "ts={} state=idle ok=1 cam_cap=camcap live=1 w={w} h={h} bytes={frame_bytes} \
                 mean={mean:.0} var={var:.0} scan=full{ts_key} jpg_bytes={} jpg_us={jpg_us} \
                 jpg_w={ow} jpg_h={oh} frames={frames} jpgs={jpgs}{tee_key}\n",
                mono_us() / 1000,
                bytes.len()
            );
            put(&status, line.as_bytes());
        }
        // ⭐ 每秒报一次"实际到手的帧率"（给判据看 —— 它才是"通路符不符合预期"的那个数 ✓）
        //    ⚠️⚠️ 要算的是【这一秒新到手多少帧】：🧪 上一版写成 `frames / 这一秒`（拿**累计**数去除）
        //    ⇒ 板上报出 **168.6/s · 189.0/s** 那种假数（真值 ~20.7 ✗）—— 🔁 又是"报数只许报量到的" ✓
        if t_start.elapsed() >= Duration::from_secs(1) {
            let df = frames - frames_last;
            let fps = df as f64 / t_start.elapsed().as_secs_f64();
            eprintln!(
                "帧率 {fps:.1}/s（这一秒 {df} 帧 · 累计 {frames} 帧 · 累计出图 {jpgs} 张 · 缩放 1/{scale}）"
            );
            frames_last = frames;
            t_start = Instant::now();
            // ⚠️ 目标出图间隔随实测帧率自适应 —— ⛔ 别写死一个"以为会有多少帧"的常数
            jpg_gap = Duration::from_secs_f64((1.0f64 / jpg_max_hz).max(1.0f64 / fps.max(1.0f64)));
        }
    }
    stop_tee(&mut tee, &mut tee_handle);
    eprintln!("收到停止信号：一共过了 {frames} 帧、出了 {jpgs} 张图");
}
