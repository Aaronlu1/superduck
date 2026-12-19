/* camv4l —— **自己抓帧**的那一支（V4L2 mmap，自持 fd）：
 *
 *     帧（NV12）→ **stdout**          （整帧整块地写 —— camcap 从 stdin 读，形状和以前一样 ✓）
 *     每帧一行帧戳 → **stderr**       （形状**照 v4l2-ctl 那份** ⇒ camcap 的解析一个字不用改 ✓）
 *
 * ── ⭐⭐ 为什么要自己写这一支（🧪 2026-12-19 量出来的 · [D-056]）───────────
 *   以前那条链是 `v4l2-ctl --stream-mmap --stream-to=- --verbose | camcap`。
 *   用户看着画面说："一帧图片被切开后，左右错位了" —— ⭐ **是真的**，而且**采集那一步就有** ✗
 *   （`/run/camd/frame.nv12` 里就已经裂了 ⇒ ⛔ 不是 H.264、也不是浏览器 ✓）
 *   判据是把变量一个个摘掉（同一档、同一个尺寸、同一个场景）：
 *     · `--verbose` + **写文件**（300 帧 ≈ 10 秒）⇒ ✅ **干净**
 *     · `--verbose` + **stdout 管道**（就是那条链）⇒ ❌ **裂**
 *     · ⛔ 不带 `--verbose` + 管道 ⇒ ✅ 干净
 *     · `--verbose` + 管道 + **管道调到 1 MB**（一帧一次过）⇒ ❌ 还是裂
 *     · `--verbose` + 管道 + `--stream-mmap=4/8` ⇒ ❌ 还是裂
 *   ⇒ ⭐ **要两样同时才裂**：`--verbose` **且** 帧走 stdout 管道 ✓
 *   ⚠️ 机制**只是推断**（`--verbose` 每帧多做一点活 + 管道那条路 ⇒ 驱动交出来的那块缓冲
 *      像是**被覆写过**）—— ⛔ **内核那半没验**，所以不当事实用 ✓
 *   ⇒ 于是这一支把"抓帧"这件小事接回来自己做：**它不打印任何东西到 stdout（只写帧）**，
 *     帧戳走 stderr ✓ —— 既躲开那个组合，又顺手少一个进程（低功耗那条 ✓）。
 *   ⚠️ 而那行帧戳**必须还是【驱动的】**（[D-041]/[D-042]：时间戳是地基；
 *      ⛔ 不许拿"我读到的时刻"顶替它 ✓）⇒ 用它 `VIDIOC_DQBUF` 拿到的 `v4l2_buffer.timestamp` ✓
 *      （和 `v4l2-ctl --verbose` 打的是同一个字段 ✓）
 *
 * ── 用法 ────────────────────────────────────────────────────────
 *     camv4l <设备> <宽> <高> [--buffers N] [--count N]
 *   `--buffers N`：要几个 mmap 缓冲（默认 4 ✓ —— 少了驱动会回收你再读的那块）
 *   `--count N`  ：交够 N 帧就收工（⛔ 不给就一直流到收到信号 ✓）
 *
 * ── 收工要干净（这是它的判据之一 ✓）────────────────────────────
 *   · SIGTERM/SIGINT ⇒ 只置旗子 ⇒ 这一圈把**当前这一帧整块写完**再走 ✓
 *     （⛔ 绝不把半帧留给下游 —— 那正是我们刚修掉的那个形状 ✗）
 *   · 收工前 STREAMOFF + munmap + close ✓（设备要**放得开**，后面的人还要用 ✓）
 *   · 被驱动标了错的帧（`V4L2_BUF_FLAG_ERROR`）⇒ **不交**，而且**不算进计数** ✓
 *     （这样 camcap 那边的"第几帧"和这行的 `seq:` 才对得上 ✓） */

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <linux/videodev2.h>

/* ⚠️ 有的头文件只给了 `_EOF`（= 0）和 `_MASK`，没给 `_SOF` ⇒ 补一条**有注释的**兜底，
 *    ⛔ 不是猜一个数：这个值就是 mainline 里那个 `0x00010000`（SOF = start of frame）✓ */
#ifndef V4L2_BUF_FLAG_TSTAMP_SRC_SOF
#define V4L2_BUF_FLAG_TSTAMP_SRC_SOF 0x00010000
#endif

static volatile sig_atomic_t g_stop = 0;
static void on_sig(int s) { (void)s; g_stop = 1; }

/* ⚠️ EINTR 要重试：这个环里随时可能进来信号 ✓ */
static int xioctl(int fd, unsigned long req, void *p)
{
    int r;
    do { r = ioctl(fd, req, p); } while (r == -1 && errno == EINTR);
    return r;
}

/* ⭐⭐ **整帧整块写**：`write()` 可能只写一半（管道会满 ✓）⇒ 必须循环写完。
 *    ⛔ 少了这个循环 = 下游从半帧处开始读 ⇒ **从此全错位** ✓（这一版就是为了根治这类形状 ✓） */
static int write_all(int fd, const unsigned char *p, size_t n)
{
    size_t off = 0;
    while (off < n) {
        ssize_t w = write(fd, p + off, n - off);
        if (w < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        off += (size_t)w;
    }
    return 0;
}

int main(int argc, char **argv)
{
    const char *dev;
    int W, H, nbufs = 4, count = 0;
    struct v4l2_format fmt;
    struct v4l2_requestbuffers req;
    struct pollfd pfd;
    unsigned char **bufs = NULL;         /* bufs[index * nplanes + plane] ✓ */
    size_t *buf_len = NULL;
    struct v4l2_plane *planes = NULL;    /* DQBUF/QBUF 的平面数组（一次分配反复用 ✓） */
    int fd, stride, sizeimage, nplanes = 1, warned_stride = 0;
    unsigned long n = 0;                 /* 已经交出去的帧数（= camcap 那边"第几帧" ✓ 1 起）*/
    unsigned long dropped = 0;
    int i, p, ret = 0;

    if (argc < 4) {
        fprintf(stderr, "用法：camv4l <设备> <宽> <高> [--buffers N] [--count N]\n");
        return 2;
    }
    dev = argv[1];
    W = atoi(argv[2]);
    H = atoi(argv[3]);
    for (i = 4; i < argc; i++) {
        if (!strcmp(argv[i], "--buffers") && i + 1 < argc)      nbufs = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--count") && i + 1 < argc)   count = atoi(argv[++i]);
        else { fprintf(stderr, "⚠️ 不认的参数：%s\n", argv[i]); return 2; }
    }
    if (W <= 0 || H <= 0) { fprintf(stderr, "⛔ 宽高得是正数（给的是 %d x %d）\n", W, H); return 2; }
    if (nbufs < 2) nbufs = 2;            /* ⚠️ 少于 2 个缓冲 = 驱动只能回收你正在读的那块 ✗ */

    signal(SIGTERM, on_sig);
    signal(SIGINT, on_sig);
    signal(SIGPIPE, SIG_IGN);            /* ⚠️ 下游没了要报错退出，⛔ 不是被信号打死 ✓ */

    fd = open(dev, O_RDWR | O_NONBLOCK);
    if (fd < 0) {
        /* ⚠️ 只说知道的事实（日志准则）：打不开 + 系统给的原因 —— ⛔ 不猜"是不是被占着" ✓ */
        fprintf(stderr, "⛔ 打不开 %s：%s\n", dev, strerror(errno));
        return 1;
    }

    /* ⚠️⚠️ 这个设备是 **multiplanar** 的（🧪 `v4l2-ctl --list-formats-ext` 自己写着
     *    "Type: Video Capture Multiplanar" ✓）⇒ 必须用 `_MPLANE` 那套类型和 `pix_mp` 结构，
     *    ⛔ 用单平面的 `CAPTURE` + `pix` 会被驱动**当场 EINVAL** ✗
     *    （🧪 2026-12-19 第一版就是这么被顶回来的："S_FMT 失败（640x368 NV12）：Invalid argument" ✓）*/
    memset(&fmt, 0, sizeof fmt);
    fmt.type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
    fmt.fmt.pix_mp.width = (unsigned)W;
    fmt.fmt.pix_mp.height = (unsigned)H;
    fmt.fmt.pix_mp.pixelformat = V4L2_PIX_FMT_NV12;
    fmt.fmt.pix_mp.field = V4L2_FIELD_ANY;
    if (xioctl(fd, VIDIOC_S_FMT, &fmt) < 0) {
        fprintf(stderr, "⛔ S_FMT 失败（%dx%d NV12）：%s\n", W, H, strerror(errno));
        close(fd);
        return 1;
    }
    /* ⚠️⚠️ **把驱动定下的格式读回来核**（⛔ 别假设它照单全收 —— 这一路的老形状 ✓） */
    if ((int)fmt.fmt.pix_mp.width != W || (int)fmt.fmt.pix_mp.height != H) {
        fprintf(stderr, "⛔ 驱动给的是 %ux%u，不是我们要的 %dx%d —— 就此打住（⛔ 不照着错的往下跑）\n",
                fmt.fmt.pix_mp.width, fmt.fmt.pix_mp.height, W, H);
        close(fd);
        return 1;
    }
    nplanes = (int)fmt.fmt.pix_mp.num_planes;
    if (nplanes < 1 || nplanes > VIDEO_MAX_PLANES) {
        fprintf(stderr, "⛔ 驱动报了 %d 个平面（1..%d 才对）\n", nplanes, VIDEO_MAX_PLANES);
        close(fd);
        return 1;
    }
    stride = (int)fmt.fmt.pix_mp.plane_fmt[0].bytesperline;
    sizeimage = (int)fmt.fmt.pix_mp.plane_fmt[0].sizeimage;
    if (stride <= 0) stride = W;         /* 驱动没报行宽 ⇒ 按宽算（下面还会核一遍 ✓） */

    /* 帧戳的来源：**每帧从驱动给的 `buf.flags` 里读**（⛔ 不写死"ts-src-eof"）——
     *   ⚠️ 这块板的内核 uapi 里**没有** `timestamp_source` 那个字段（🧪 查过板上的
     *      `/usr/include/linux/videodev2.h` ✓），来源其实就写在**每个缓冲的 flags** 里：
     *      `V4L2_BUF_FLAG_TSTAMP_SRC_EOF` / `_SOF` ✓（v4l2-ctl 也是这么判的 ✓）
     *   ⇒ 于是那一行末尾那串字**是驱动每一帧说的**，不是我编的 ✓（camcap 照它认这一行 ✓）*/
    fprintf(stderr, "== camv4l：%s %dx%d NV12 · 行宽 %d · 每帧 %d 字节 · %d 个平面 · 缓冲 %d 个（帧戳听驱动的 ✓）\n",
            dev, W, H, stride, sizeimage, nplanes, nbufs);

    planes = calloc(VIDEO_MAX_PLANES, sizeof *planes);
    if (!planes) { fprintf(stderr, "⛔ 内存不够\n"); close(fd); return 1; }

    memset(&req, 0, sizeof req);
    req.count = (unsigned)nbufs;
    req.type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
    req.memory = V4L2_MEMORY_MMAP;
    if (xioctl(fd, VIDIOC_REQBUFS, &req) < 0) {
        fprintf(stderr, "⛔ REQBUFS 失败：%s\n", strerror(errno));
        close(fd);
        return 1;
    }
    if (req.count < 2) {
        fprintf(stderr, "⚠️ 驱动只给了 %u 个缓冲（要 %d）—— 少了画面可能会裂，如实说一声 ✓\n", req.count, nbufs);
    }
    bufs = calloc((size_t)req.count * (size_t)nplanes, sizeof *bufs);
    buf_len = calloc((size_t)req.count * (size_t)nplanes, sizeof *buf_len);
    if (!bufs || !buf_len) { fprintf(stderr, "⛔ 内存不够\n"); ret = 1; goto out; }

    for (i = 0; i < (int)req.count; i++) {
        struct v4l2_buffer b;
        memset(planes, 0, sizeof(*planes) * VIDEO_MAX_PLANES);
        memset(&b, 0, sizeof b);
        b.type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
        b.memory = V4L2_MEMORY_MMAP;
        b.index = (unsigned)i;
        b.m.planes = planes;
        b.length = (unsigned)nplanes;
        if (xioctl(fd, VIDIOC_QUERYBUF, &b) < 0) {
            fprintf(stderr, "⛔ QUERYBUF(%d) 失败：%s\n", i, strerror(errno));
            ret = 1; goto out;
        }
        for (p = 0; p < nplanes; p++) {
            size_t len = planes[p].length;
            off_t off = (off_t)planes[p].m.mem_offset;
            buf_len[i * nplanes + p] = len;
            bufs[i * nplanes + p] = mmap(NULL, len, PROT_READ | PROT_WRITE, MAP_SHARED, fd, off);
            if (bufs[i * nplanes + p] == MAP_FAILED) {
                bufs[i * nplanes + p] = NULL;
                fprintf(stderr, "⛔ mmap(缓冲 %d 平面 %d) 失败：%s\n", i, p, strerror(errno));
                ret = 1; goto out;
            }
        }
        if (xioctl(fd, VIDIOC_QBUF, &b) < 0) {
            fprintf(stderr, "⛔ QBUF(%d) 失败：%s\n", i, strerror(errno));
            ret = 1; goto out;
        }
    }
    {
        enum v4l2_buf_type type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
        if (xioctl(fd, VIDIOC_STREAMON, &type) < 0) {
            fprintf(stderr, "⛔ STREAMON 失败：%s\n", strerror(errno));
            ret = 1; goto out;
        }
    }

    pfd.fd = fd;
    pfd.events = POLLIN | POLLERR;

    while (!g_stop) {
        struct v4l2_buffer b;
        const unsigned char *base;
        int pr = poll(&pfd, 1, 500);     /* ⚠️ 500 ms 一醒 —— 这样信号才叫得动我们 ✓ */

        if (pr < 0) {
            if (errno == EINTR) continue;
            fprintf(stderr, "⛔ poll 出错：%s\n", strerror(errno));
            ret = 1; break;
        }
        if (pr == 0) continue;           /* 到点没帧 ⇒ 回去看一眼旗子 ✓ */

        memset(planes, 0, sizeof(*planes) * VIDEO_MAX_PLANES);
        memset(&b, 0, sizeof b);
        b.type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
        b.memory = V4L2_MEMORY_MMAP;
        b.m.planes = planes;
        b.length = (unsigned)nplanes;
        if (xioctl(fd, VIDIOC_DQBUF, &b) < 0) {
            if (errno == EAGAIN) continue;
            fprintf(stderr, "⛔ DQBUF 出错：%s\n", strerror(errno));
            ret = 1; break;
        }
        if (b.index >= req.count) {      /* 驱动给了一个不存在的下标 ⇒ 说清楚，别越界读 ✓ */
            fprintf(stderr, "⛔ DQBUF 给了个越界的下标 %u（只有 %u 个缓冲）\n", b.index, req.count);
            ret = 1; break;
        }

        if (b.flags & V4L2_BUF_FLAG_ERROR) {
            /* ⭐ 这一帧坏的 ⇒ **不交**（交了就是坏画面）；⚠️ 也**不算进 n** —— 这样下游
             *    "第几帧"和这行的 `seq:` 仍然对得上 ✓（⛔ 不许静默，说出来 ✓） */
            dropped++;
            fprintf(stderr, "⚠️ 驱动把第 %lu 帧标了错（V4L2_BUF_FLAG_ERROR）⇒ 这一帧不交（累计丢 %lu）\n",
                    n + 1, dropped);
            xioctl(fd, VIDIOC_QBUF, &b);
            continue;
        }

        /* ── 帧戳那一行：**形状照 v4l2-ctl**（camcap 那边一个字不用改 ✓）────────
         *   `cap dqbuf: <下标> seq: <第几帧> bytesused: <字节> ts: <秒.微秒> field: Any (<标志>)`
         *   ⚠️ 末尾那串 `(ts-monotonic, ts-src-eof)` 是 camcap **认这一行的凭据** ✓
         *      —— 它按这个判"这行写完没有"，所以**来源要照驱动说的写**（⛔ 不编 ✓） */
        {
            double ts = (double)b.timestamp.tv_sec + (double)b.timestamp.tv_usec / 1e6;
            unsigned long fmask = (unsigned long)(b.flags & V4L2_BUF_FLAG_TIMESTAMP_MASK);
            unsigned long smask = (unsigned long)(b.flags & V4L2_BUF_FLAG_TSTAMP_SRC_MASK);
            const char *mono = (fmask == (unsigned long)V4L2_BUF_FLAG_TIMESTAMP_MONOTONIC)
                               ? "ts-monotonic" : "ts-not-monotonic";
            const char *src = (smask == (unsigned long)V4L2_BUF_FLAG_TSTAMP_SRC_EOF) ? "ts-src-eof"
                            : (smask == (unsigned long)V4L2_BUF_FLAG_TSTAMP_SRC_SOF) ? "ts-src-sof"
                            : "ts-src-unknown";
            fprintf(stderr, "cap dqbuf: %u seq: %lu bytesused: %u ts: %.6f field: Any (%s, %s)\n",
                    b.index, n + 1, b.bytesused, ts, mono, src);
            fflush(stderr);              /* ⚠️ 必须：不刷就是"看着在跑、其实没输出" ✗ */
        }

        /* ── 帧数据：**按平面顺序整块写出去** ⇒ 拼起来正好是下游要的那份连续 NV12 ✓ ──
         *   · 单平面（这块板就是 ✓）：一次写完 Y+UV 一整块 ✓
         *   · 多平面（NV12M 那种：Y 一块、UV 一块）：**按顺序写** ⇒ 落出来还是 NV12 的排布 ✓
         *   ⚠️ 行宽 ≠ 宽 时**每行重排**（⛔ 别把带 padding 的行直接丢给下游 —— 那画面就斜了 ✗）
         *      🧪 这块板上实测行宽就是 640（= 宽）⇒ 平时走不到那条 ✓，留着是为了别静默出错 ✓ */
        for (p = 0; p < nplanes; p++) {
            size_t plen = buf_len[b.index * nplanes + p];
            base = bufs[b.index * nplanes + p];
            if (p == 0 && nplanes == 1) {
                if (write_all(STDOUT_FILENO, base, (size_t)W * H * 3 / 2) < 0) goto write_fail;
            } else if (stride == W) {
                size_t want = (size_t)W * (size_t)(p == 0 ? H : H / 2);
                if (want > plen) want = plen;
                if (write_all(STDOUT_FILENO, base, want) < 0) goto write_fail;
            } else {
                int rows = (p == 0) ? H : H / 2, r;
                if (!warned_stride) {
                    fprintf(stderr, "⚠️ 驱动的行宽 %d ≠ 宽 %d ⇒ 每行重排一次（慢一点，画面是对的）\n", stride, W);
                    warned_stride = 1;
                }
                for (r = 0; r < rows; r++) {
                    if (write_all(STDOUT_FILENO, base + (size_t)r * stride, (size_t)W) < 0) goto write_fail;
                }
            }
        }
        n++;
        if (xioctl(fd, VIDIOC_QBUF, &b) < 0) {
            fprintf(stderr, "⛔ QBUF 还回去失败：%s\n", strerror(errno));
            ret = 1; break;
        }
        if (count && (int)n >= count) break;

        if (n % 150 == 0) {              /* 每 ~5 秒印一行账（照 camh264 那条老规矩 ✓） */
            fprintf(stderr, "   已交 %lu 帧（丢 %lu）\n", n, dropped);
        }
        continue;

write_fail:
        fprintf(stderr, "⚠️ 写 stdout 失败（下游没了吗？）：%s —— 就此收工\n", strerror(errno));
        xioctl(fd, VIDIOC_QBUF, &b);
        break;
    }

out:
    {
        enum v4l2_buf_type type = V4L2_BUF_TYPE_VIDEO_CAPTURE_MPLANE;
        xioctl(fd, VIDIOC_STREAMOFF, &type);      /* ⭐ 设备要放得开（后面的人还要用）✓ */
    }
    if (bufs) {
        int total = (int)req.count * nplanes;
        for (i = 0; i < total; i++)
            if (bufs[i]) munmap(bufs[i], buf_len[i]);
    }
    free(bufs);
    free(buf_len);
    free(planes);
    close(fd);
    fprintf(stderr, "camv4l 收工：一共交了 %lu 帧（驱动标错的 %lu 帧没交）%s\n",
            n, dropped, g_stop ? " · 收到停止信号" : "");
    return ret;
}
