/* camh264 —— 薄壳：把 stdin 上的 **NV12 帧流**用 **VPU（MPP）** 编成 **H.264** 写到 stdout
 *
 *   camh264 <w> <h> [<fps>] [<bps>]
 *
 *   stdin ：一帧接一帧的 NV12（**紧凑**：w*h*1.5 字节一帧）—— 和 camcap 抓的那份一模一样 ✓
 *   stdout：每个包 = 一行头 + 负载（**Annex-B** H.264）：
 *              PKT <len> <eoi> <frame_index>\n
 *              然后紧跟 <len> 字节
 *   stderr：进度/统计（每 50 帧一行 ✓）
 *
 * ── ⭐⭐ 为什么是"薄壳"（照 camjpeg / camcap 那套形状）────────────────
 *   ⛔ **不把编码塞进 camcap**：那会让 camcap 失去它文件头写着的两条设计
 *      （**零依赖** + **能在宿主机上测**）✗ ⇒ 单起一个长命的小工具 ✓
 *      （一次 fork 的长命孩子 ✓ —— 和上游 `v4l2-ctl` 同一个套路 ✓；⛔ 不是"每帧 fork"那套 ✗）
 *
 * ── ⛔ 关于 API 用法（这条是纪律，不是备注）──────────────────────────
 *   **照着板上真编过的那份源码写**（`rockchip-linux/mpp` @ `9b56348c…` ✓ [D-047]）：
 *     · 配置键的清单 = `utils/mpi_enc_utils.c: mpi_enc_cfg_setup()`（唯一权威 ✓）
 *     · 调用顺序     = `test/mpi_enc_test.c: enc_test()`（同上 ✓）
 *   ⭐ 而且**必须用真头文件**（⛔ 不许手抄结构体/自己写 FFI）——
 *      🧪 2026-12-17 实测：`mpp_buffer_group_get_internal` 在 **.so 里根本没有导出**，
 *      它是 `inc/mpp_buffer.h` 里的一个**宏** ⇒ 手写 FFI 会在这一步**静默翻车** ✓
 *
 * ── 低延迟那几处的取舍 ──────────────────────────────────────────────
 *   · `rc:mode = CBR` + `bps_target` 由参数给（默认 1.5 Mbps）
 *   · ⛔ 不设 ref cfg（先用默认）—— 若默认带 B 帧，浏览器照旧能解（只多一帧延迟 ✓）
 *   · payload 是 **Annex-B** ⇒ 浏览器那边用 WebCodecs 的 `avc:{format:'annexb'}` 解，
 *     **SPS/PPS 随 IDR 在带内** ✓ ⇒ ⛔ 不用额外造 avcC/muxer ✓
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <time.h>
#include <sys/stat.h>

#include "rk_mpi.h"
#include "rk_venc_cfg.h"

/* ⚠️ MPP 的样例用它算缓冲大小（`utils/mpi_enc_utils.c` 那行 frame_size ✓）——
 *    ⛔ 别指望我们 include 的这几个头恰好带它（🧪 2026-12-19 就是这里编不过 ✗）⇒ 自己带一份 ✓ */
#ifndef MPP_ALIGN
#define MPP_ALIGN(x, a) (((x) + ((a) - 1)) & ~((a) - 1))
#endif
#include "mpp_buffer.h"
#include "mpp_frame.h"
#include "mpp_packet.h"

static int64_t now_us(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000000LL + ts.tv_nsec / 1000;
}

#define CHECK(what, ret)                                                   \
    do {                                                                   \
        if ((ret)) {                                                       \
            fprintf(stderr, "❌ %s 失败：ret=%d\n", (what), (int)(ret));    \
            goto OUT;                                                      \
        }                                                                  \
    } while (0)

/* ⭐ 把一个包**送出去** —— 两种落点，**同一个形状**（`PKT <len> <eoi> <idx>` 行头 + 负载）：
 *   · 没给 `--out-dir` ⇒ 走 stdout（给人看/给管道用 ✓）
 *   · 给了 ⇒ 写成 `DIR/<idx>.nal`（**每个文件自带头** ⇒ 读的人不用懂 H.264 ✓），
 *     并按 `--keep` **只留最近 N 个**（环形 ✓ —— ⛔ 不这么做 `tmpfs` 会被撑爆 ✗）*/
static int emit_pkt(const char *dir, int keep, int idx, int eoi, int64_t ts_us,
                    const uint8_t *pre, size_t pre_len,
                    const uint8_t *p, size_t len)

{
    char path[512];
    FILE *f;
    size_t total = pre_len + len;   /* ⭐ 参数集那几个字节也算进 `len`（读的人只认这个数 ✓） */
    if (!dir) {
        printf("PKT %zu %d %d %lld\n", total, eoi, idx, (long long)ts_us);
        if (pre_len) fwrite(pre, 1, pre_len, stdout);
        fwrite(p, 1, len, stdout);
        fflush(stdout);   /* ⚠️ 必须：不刷就是"看着在跑、其实没输出" ✗ */
        return 0;
    }
    snprintf(path, sizeof path, "%s/%06d.nal", dir, idx);
    f = fopen(path, "wb");
    if (!f) { fprintf(stderr, "❌ 打不开 %s\n", path); return -1; }
    fprintf(f, "PKT %zu %d %d %lld\n", total, eoi, idx, (long long)ts_us);   /* ⭐ 同一个形状 ✓ */
    if (pre_len) fwrite(pre, 1, pre_len, f);
    fwrite(p, 1, len, f);
    fclose(f);
    if (keep > 0 && idx - keep >= 0) {
        snprintf(path, sizeof path, "%s/%06d.nal", dir, idx - keep);
        remove(path);                               /* ⭐ 环形：老的删掉 ✓ */
    }
    return 0;
}

/* ⭐⭐ 扫一个包里的 NAL：① 有没有 IDR(5) ② 有没有 SPS(7) ③ 把 SPS/PPS 那几段**抠出来**（含起始码）
 *
 *   ⚠️⚠️ **为什么要干这个**（🧪 2026-12-19 用户报"页面啥也没有"查出来的真因）：
 *      MPP **只在【第一个包】里给 SPS/PPS** —— 后面每个 GOP 头只有 `[6,6,5]`（没有 7/8）✗
 *      而我们的环形只留最近 `--keep` 个包（60 个 ≈ **2 秒 @30fps**）⇒
 *      **晚进来的观众**（刷新一下页面 / 租约跑了两秒之后才打开 / 断线重连）
 *      就**永远拿不到参数集** ⇒ 解不出 codec 串、建不起解码器 ⇒ **页面一直是黑的** ✗✗
 *      （🔁 而我上一轮"验过"的那四项全是 curl 层面的 ⇒ 没走"真拿浏览器播"那条路 ✓）
 *   ⇒ 解法就是 H.264 流的**标准做法**：把参数集记下来，**在每一个 IDR 包前面重复一遍** ✓
 *      （WebCodecs 的 `avc:{format:'annexb'}` 本来就是这个期待：参数集在带内、随关键帧重复 ✓
 *         —— 我们当初选 annexb 就为了"不用造 avcC"，那这一半也得跟着做到位 ✓）
 *   ⭐ 判据（读的人看得见）：**每个含 IDR 的包，头两个 NAL 该是 `[7, 8, …]`** ✓ */
static void scan_pkt(const uint8_t *p, size_t len, int *idr, int *has_sps,
                     uint8_t *out, size_t out_cap, size_t *out_len)
{
    size_t i = 0, start = 0, n = 0;
    int cur = -1;
    *idr = 0; *has_sps = 0; *out_len = 0;
    while (i + 3 < len) {
        size_t sc = 0;
        if (p[i] == 0 && p[i + 1] == 0) {
            if (p[i + 2] == 1) sc = 3;                                   /* 3 字节起始码 ✓ */
            else if (p[i + 2] == 0 && i + 4 < len && p[i + 3] == 1) sc = 4;  /* 4 字节 ✓ */
        }
        if (!sc) { i++; continue; }
        if (cur == 7 || cur == 8) {            /* 上一段（SPS/PPS）到这儿结束 ⇒ 收下它 */
            size_t seg = i - start;
            if (n + seg <= out_cap) { memcpy(out + n, p + start, seg); n += seg; }
        }
        cur = p[i + sc] & 0x1F;
        start = i;
        if (cur == 5) *idr = 1;
        if (cur == 7) *has_sps = 1;
        i += sc;
    }
    if (cur == 7 || cur == 8) {                /* 末尾那一段 ✓ */
        size_t seg = len - start;
        if (n + seg <= out_cap) { memcpy(out + n, p + start, seg); n += seg; }
    }
    *out_len = n;
}

/* ── ⭐⭐ 灰世界白平衡 + 饱和度（[D-059]）─────────────────────────────
 *
 *   🧪 2026-12-19 量的（用户报"可以看了，但是没有颜色"）：**不是没有颜色，是没校准** ——
 *      那一帧 U 均值 **117.7** · V 均值 **124.7**（中性该是 128）· 而**标准差 12.6/6.8、范围 66..144**
 *      ⇒ ⭐ **色度信息是在的**，只是**没做白平衡**（这颗板子没接 Rockchip 那套 3A）⇒ RAW 直出 ⇒ 发绿 + 发闷 ✓
 *   ⭐ 做法（**工程近似，⛔ 不是色彩科学**）：
 *        U' = 128 + (U − 128) × gU × sat        gU = 128 / meanU（每帧统计）
 *      · **增益 clamp 到 [0.6, 1.6]** —— ⚠️ 灰世界的经典失效是"场景整体一色"（整幅蓝天/整面红墙）
 *        会把颜色拉掉 ✗ ⇒ 必须给它一个上下限 ✓
 *      · **时间平滑**（0.85 旧 + 0.15 新）—— ⛔ 免得亮度一变增益就跳（画面"呼吸" ✗）
 *      · 只动 **UV 平面**（Y 一个字节不改 ✓）⇒ 亮度那套（AE 用的均值/方差）不受影响 ✓
 *   ⚠️ 它只改**这一支的输出** ⇒ 「人看」那条有颜色了，而**算法那条的 raw 一个字节没动** ✓
 *   ⚠️ 没做 **CCM**（色彩矩阵）⇒ 严格说颜色仍不是"校正过的"；这是甲方案的已知上限 ✓ */
static void wb_apply(uint8_t *frm, size_t w, size_t h, double sat,
                     double *cU_io, double *cV_io, unsigned long *n_io)
{
    size_t n = w * h / 2;                 /* UV 平面字节数（U/V 交错 ✓） */
    uint8_t *uv = frm + w * h;
    size_t i, cnt = n / 2;
    double su = 0, sv = 0, cu, cv, du, dv;
    int iu, iv;

    if (n < 64) return;
    for (i = 0; i + 1 < n; i += 2) { su += uv[i]; sv += uv[i + 1]; }
    /* ⭐⭐ **要抹掉的是"均值离 128 多远"** —— ⛔ 不是"乘一个增益"：
     *   🧪 2026-12-19 第一版写成 `U' = 128 + (U−128)×g`（g = 128/meanU）⇒ **把偏色【放大】了** ✗
     *      （色度是**以 128 为中心**的：均值 117.7 时偏离是 −10.3，乘 1.09 ⇒ 变成 −11.2 ✗✗）
     *   ⭐ 正解 = 把**均值本身搬到 128**，再按 `sat` 放大剩下的起伏：
     *        U' = 128 + (U − 平移后的中心) × sat
     *      ⇒ 均值落在 128（不偏色）✓ 而起伏 ×sat（有颜色）✓
     *   ⚠️ 平移量**要 clamp**（±24）：灰世界的经典失效是"场景整体一色"，
     *      那时"整幅都在 117"其实是**真的颜色**（蓝天/红墙）⇒ 拉满就把颜色抹平了 ✗ */
    su /= cnt; sv /= cnt;
    du = su - 128.0; if (du > 24.0) du = 24.0; if (du < -24.0) du = -24.0;
    dv = sv - 128.0; if (dv > 24.0) dv = 24.0; if (dv < -24.0) dv = -24.0;
    cu = 128.0 + du;
    cv = 128.0 + dv;
    if (*n_io > 0) { cu = 0.85 * (*cU_io) + 0.15 * cu; cv = 0.85 * (*cV_io) + 0.15 * cv; }
    *cU_io = cu; *cV_io = cv; (*n_io)++;

    /* ⚠️ 用定点（×256）算 —— 每帧 ~12 万次乘加，浮点在这块板子上是白付的钱 ✓ */
    iu = (int)(sat * 256.0 + 0.5);
    iv = iu;
    for (i = 0; i + 1 < n; i += 2) {
        int u = 128 + ((int)(((double)uv[i]     - cu) * 256.0) * iu >> 16);
        int v = 128 + ((int)(((double)uv[i + 1] - cv) * 256.0) * iv >> 16);
        uv[i]     = (uint8_t)(u < 0 ? 0 : (u > 255 ? 255 : u));
        uv[i + 1] = (uint8_t)(v < 0 ? 0 : (v > 255 ? 255 : v));
    }
}

int main(int argc, char **argv)
{
    int ret = -1;
    /* ⚠️ **默认值不从这里取 argv** —— 位置参数统一在下面那个循环里认 ✓
     *    （🧪 2026-12-17 第二处同款：初始值还写着 `argc > 4 ? atoi(argv[4])` ⇒
     *     写 `… 20 --out-dir X` 时它把 `--out-dir` 取成 bps ⇒ 印出 `0 bps` ✗） */
    int w = 640;
    int h = 480;
    int fps = 20;
    int bps = 1500000;
    const char *out_dir = NULL;      /* ⭐ 给了就写文件（不给就走 stdout ✓） */
    int keep = 60;                   /* ⭐ 环形保留数（默认 ≈3 秒 @20fps ✓） */
    int i;

    MppCtx ctx = NULL;
    MppApi *mpi = NULL;
    MppEncCfg cfg = NULL;
    MppBufferGroup grp = NULL;
    MppBuffer frm_buf = NULL, pkt_buf = NULL;
    MppFrame frame = NULL;
    MppPacket packet = NULL;
    MppPollType timeout = MPP_POLL_BLOCK;
    size_t frame_size;                                   /* 紧凑 NV12 每帧多少字节 ✓ */
    size_t y_size = 0, mpp_size = 0;                     /* MPP 那边：Y 对齐后多大 · 总缓冲多大 ✓ */
    uint8_t *in = NULL;
    int idx = 0;
    int64_t t0 = 0, t1 = 0, work_us = 0, first_us = 0;
    uint8_t ps[512];                                     /* ⭐ SPS+PPS 那几段（≈40 字节，留足 ✓） */
    size_t ps_len = 0;
    int have_ps = 0;
    int wb_on = 1;                        /* ⭐ 白平衡默认开（人看那条要有颜色 ✓ [D-059]）*/
    double sat = 1.35;                    /* 饱和度（1 = 原样 ✓）*/
    double cU = 128.0, cV = 128.0;        /* 平滑用的上一帧中心（该落在 128 ✓）*/
    unsigned long nwb = 0;

    /* ⚠️⚠️ **位置参数只认"不像选项的词"**（🧪 2026-12-17 撞的：写成 `camh264 640 480 20 --out-dir X`
     *   ⇒ 那会儿 `--out-dir` 被当成第 4 个位置参数（= `bps` ✗）⇒ `atoi` 得 0 ⇒ CBR 目标 0
     *   ⇒ **一个包都编不出来、而且不报错** ✗ —— 「看着在跑、其实没做事」那条的老形状 ✓） */
    {
        int pos = 0;
        for (i = 1; i < argc; i++) {
            if (!strcmp(argv[i], "--out-dir") && i + 1 < argc)   { out_dir = argv[++i]; continue; }
            if (!strcmp(argv[i], "--keep") && i + 1 < argc)      { keep = atoi(argv[++i]); continue; }
            if (!strcmp(argv[i], "--no-wb"))                     { wb_on = 0; continue; }
            if (!strcmp(argv[i], "--sat") && i + 1 < argc)       { sat = atof(argv[++i]); continue; }
            if (!strncmp(argv[i], "--", 2)) { fprintf(stderr, "⚠️ 不认的参数：%s\n", argv[i]); return 2; }
            switch (pos++) {
            case 0: w = atoi(argv[i]); break;
            case 1: h = atoi(argv[i]); break;
            case 2: fps = atoi(argv[i]); break;
            case 3: bps = atoi(argv[i]); break;
            default: fprintf(stderr, "⚠️ 多出来的位置参数：%s\n", argv[i]); return 2;
            }
        }
    }
    if (out_dir) mkdir(out_dir, 0755);   /* ⭐ 目录生命周期由 caller 管（camd 在租约结束删它 ✓） */

    /* ⚠️⚠️⚠️ **这一行和下面那个对齐检查，都必须等【参数解析完】才能算** ——
     *   🧪 2026-12-18 抓到的真 bug：它俩原来写在解析**之前**（那时 w/h 还是默认的 640×480）⇒
     *     · `每帧` 永远是 **460800**（= 640×480×1.5）⇒ **除了 640×480，别的尺寸全是错位读** ✗
     *       （每帧读 460800 字节而实际帧只有 w×h×1.5 ⇒ 画面**撕裂/滚动**，而**包照出、大小也正常**
     *        ⇒ ⛔ 典型的"看着在跑、其实是坏的" ✓）
     *     · 那个 16 对齐检查**永远查的是 640×480** ⇒ 请求 640×360 也照过 ✓（于是 MPP 拿到 360 的 stride）
     *   ⇒ 起因只是**顺序**：`w/h` 是解析后才定的，而 frame_size 却按解析前的值算了 ✓
     *   🔁 教训：**"从参数推出来的东西"不能写在解析参数之前**（这一处活了三周，因为我们都只用 640×480 ✓） */
    /* ⚠️⚠️ **MPP 要的帧缓冲不是「紧紧挨着」那种**（[D-059] 续 · 🧪 2026-12-19 查出来的）：
     *   🧪 2026-12-19 拿受控实验量过（喂已知 UV 的合成帧）：**这一路会把色度横着压掉一半** ✗
     *      （喂 40→216 的横向渐变 ⇒ 解回来是 fed(2x mod 640) —— 相当于**又降了一次采样** ✓）
     *   ⚠️ 而 MPP 样例 utils/utils.c 里写明了：**色度紧跟在 Y 后面**（buf_c = buf + hor_stride*ver_stride ✓）
     *      ⇒ 排法就是「紧凑 NV12」✓（顺带记一笔：我一开始猜「UV 要按 64 对齐另起」✗ —— 那是错的 ✓）*/
    frame_size = (size_t)w * (size_t)h * 3 / 2;          /* 紧凑 NV12 ✓ */
    if (w % 16 || h % 16) {
        fprintf(stderr, "⚠️ 宽高都要 16 对齐（MPP 的 stride 要求）：w=%d h=%d\n", w, h);
        return 2;
    }

    fprintf(stderr, "== camh264：%dx%d · %d fps · %d bps · 每帧 %zu 字节（NV12）· 落点=%s%s · 白平衡 %s（饱和 %.2f）\n",
            w, h, fps, bps, frame_size,
            out_dir ? out_dir : "stdout", out_dir ? "（环形 keep）" : "",
            wb_on ? "开（灰世界 · [D-059]）" : "关", sat);

    in = malloc(frame_size);
    if (mpp_size != frame_size)
        fprintf(stderr, "   UV 平面按 MPP 的对齐放在 %zu 处（紧凑排法会放在 %zu，差 %zu 字节）\n",
                y_size, (size_t)w * h, y_size - (size_t)w * h);
    if (!in) { fprintf(stderr, "❌ malloc %zu 失败\n", frame_size); return 2; }

    CHECK("mpp_create", mpp_create(&ctx, &mpi));
    CHECK("MPP_SET_OUTPUT_TIMEOUT", mpi->control(ctx, MPP_SET_OUTPUT_TIMEOUT, &timeout));
    CHECK("mpp_init(MPP_CTX_ENC, AVC)", mpp_init(ctx, MPP_CTX_ENC, MPP_VIDEO_CodingAVC));
    CHECK("mpp_enc_cfg_create", mpp_enc_cfg_create(&cfg, 0));
    CHECK("MPP_ENC_GET_CFG", mpi->control(ctx, MPP_ENC_GET_CFG, cfg));

    /* ── 配置键：照 utils/mpi_enc_utils.c: mpi_enc_cfg_setup() 那份清单 ✓ ── */
    mpp_enc_cfg_set_s32(cfg, "codec:type", MPP_VIDEO_CodingAVC);
    mpp_enc_cfg_set_s32(cfg, "prep:width", w);
    mpp_enc_cfg_set_s32(cfg, "prep:height", h);
    mpp_enc_cfg_set_s32(cfg, "prep:hor_stride", w);
    mpp_enc_cfg_set_s32(cfg, "prep:ver_stride", h);
    mpp_enc_cfg_set_s32(cfg, "prep:format", MPP_FMT_YUV420SP);
    mpp_enc_cfg_set_s32(cfg, "prep:range", MPP_FRAME_RANGE_JPEG);
    mpp_enc_cfg_set_s32(cfg, "rc:mode", MPP_ENC_RC_MODE_CBR);
    mpp_enc_cfg_set_u32(cfg, "rc:max_reenc_times", 0);
    mpp_enc_cfg_set_u32(cfg, "rc:super_mode", 0);
    mpp_enc_cfg_set_u32(cfg, "rc:drop_mode", MPP_ENC_RC_DROP_FRM_DISABLED);
    mpp_enc_cfg_set_u32(cfg, "rc:drop_thd", 20);
    mpp_enc_cfg_set_u32(cfg, "rc:drop_gap", 1);
    mpp_enc_cfg_set_s32(cfg, "rc:fps_in_flex", 0);
    mpp_enc_cfg_set_s32(cfg, "rc:fps_in_num", fps);
    mpp_enc_cfg_set_s32(cfg, "rc:fps_in_denom", 1);
    mpp_enc_cfg_set_s32(cfg, "rc:fps_out_flex", 0);
    mpp_enc_cfg_set_s32(cfg, "rc:fps_out_num", fps);
    mpp_enc_cfg_set_s32(cfg, "rc:fps_out_denom", 1);
    mpp_enc_cfg_set_s32(cfg, "rc:bps_target", bps);
    mpp_enc_cfg_set_s32(cfg, "rc:bps_max", bps * 17 / 16);
    mpp_enc_cfg_set_s32(cfg, "rc:bps_min", bps * 15 / 16);
    mpp_enc_cfg_set_s32(cfg, "rc:qp_init", -1);
    mpp_enc_cfg_set_s32(cfg, "rc:qp_max", 51);
    mpp_enc_cfg_set_s32(cfg, "rc:qp_min", 10);
    mpp_enc_cfg_set_s32(cfg, "rc:qp_max_i", 51);
    mpp_enc_cfg_set_s32(cfg, "rc:qp_min_i", 10);
    mpp_enc_cfg_set_s32(cfg, "rc:qp_ip", 2);
    mpp_enc_cfg_set_s32(cfg, "rc:fqp_min_i", 10);
    mpp_enc_cfg_set_s32(cfg, "rc:fqp_max_i", 45);
    mpp_enc_cfg_set_s32(cfg, "rc:fqp_min_p", 10);
    mpp_enc_cfg_set_s32(cfg, "rc:fqp_max_p", 45);
    CHECK("MPP_ENC_SET_CFG", mpi->control(ctx, MPP_ENC_SET_CFG, cfg));

    /* ── 缓冲：输入帧 + 输出包（⚠️ 用那个**宏** ⇒ 必须带真头文件 ✓）── */
    CHECK("mpp_buffer_group_get_internal",
          mpp_buffer_group_get_internal(&grp, MPP_BUFFER_TYPE_DRM | MPP_BUFFER_FLAGS_CACHABLE));
    CHECK("mpp_buffer_get(输入帧)", mpp_buffer_get(grp, &frm_buf, frame_size));   /* ⭐ 按 MPP 的对齐分配 ✓ */
    CHECK("mpp_buffer_get(输出包)", mpp_buffer_get(grp, &pkt_buf, frame_size));

    t0 = now_us();
    while (fread(in, 1, frame_size, stdin) == frame_size) {
        void *frm_ptr = mpp_buffer_get_ptr(frm_buf);
        uint8_t *out_ptr;
        size_t len;
        int eoi = 0;
        int64_t ts_us = 0;
        int64_t t_w0 = now_us();   /* ⭐ **拿到帧之后**才开始计时 —— ⛔ 别把等帧的时间算成工作 ✗
                                    *   （🧪 2026-12-17：第一版拿"全程/帧数"当工作耗时 ⇒ 印了 46 ms
                                    *     而那个数其实就是**帧间隔**（相机 20 fps ⇒ 47 ms）✗） */

        memcpy(frm_ptr, in, frame_size);
        if (wb_on) wb_apply((uint8_t *)frm_ptr, w, h, sat, &cU, &cV, &nwb);   /* [D-059] 只动 UV ✓ */
        CHECK("mpp_frame_init", mpp_frame_init(&frame));
        mpp_frame_set_width(frame, w);
        mpp_frame_set_height(frame, h);
        mpp_frame_set_hor_stride(frame, w);
        mpp_frame_set_ver_stride(frame, h);
        mpp_frame_set_fmt(frame, MPP_FMT_YUV420SP);
        mpp_frame_set_eos(frame, 0);
        mpp_frame_set_buffer(frame, frm_buf);
        ts_us = now_us();
        mpp_frame_set_pts(frame, ts_us);        /* ⭐ 带上单调时基（和 camcap 那条同一把尺子 ✓） */
        CHECK("encode_put_frame", mpi->encode_put_frame(ctx, frame));
        mpp_frame_deinit(&frame);
        frame = NULL;

        /* 一帧一个包（我们没开 partition/低延迟分片 ✓）—— 收到就写出去 ✓ */
        CHECK("mpp_packet_init_with_buffer", mpp_packet_init_with_buffer(&packet, pkt_buf));
        CHECK("encode_get_packet", mpi->encode_get_packet(ctx, &packet));
        out_ptr = mpp_packet_get_pos(packet);
        len = mpp_packet_get_length(packet);
        eoi = mpp_packet_get_eos(packet) ? 1 : 0;
        if (len) {
            /* ⭐⭐ 参数集：记下第一次见到的 SPS/PPS，**在每个 IDR 前面重复一遍**
             *    （这样"晚进来的观众"也解得动 —— 见 `scan_pkt` 那段 ✓） */
            int is_idr = 0, has_sps = 0;
            size_t got = 0;
            scan_pkt(out_ptr, len, &is_idr, &has_sps, ps, sizeof ps, &got);
            if (got) { ps_len = got; have_ps = 1; }
            const uint8_t *pre = NULL;
            size_t pre_len = 0;
            if (is_idr && have_ps && !has_sps) { pre = ps; pre_len = ps_len; }
            CHECK("写包", emit_pkt(out_dir, keep, idx, eoi, ts_us, pre, pre_len, out_ptr, len));
            if (!first_us) first_us = now_us();          /* ⭐ 收下第一帧的时刻（算"读+编"的账 ✓） */
        }
        mpp_packet_deinit(&packet);
        packet = NULL;
        work_us += now_us() - t_w0;   /* ⭐ 拷贝 + 编码 + 写出（**不含**等帧 ✓） */
        idx++;
        if (idx == 1 || idx % 50 == 0) {   /* ⭐ 第 1 帧也报一次（增益看得见 ✓）*/
            t1 = now_us();
            /* ⭐ 把白平衡那两个增益报出来（看得见 —— 判据要能读到一个数 ✓ [D-059]）*/
            fprintf(stderr, "   已编 %d 帧 · %.1f fps（含读 stdin）· 白平衡中心 U %.1f / V %.1f\n",
                    idx, idx * 1e6 / (double)(t1 - t0), wb_on ? cU : 128.0, wb_on ? cV : 128.0);
        }
    }

    /* ── EOS：把最后那几帧排干（⛔ 不排干就会丢尾巴 ✓）── */
    CHECK("mpp_frame_init(EOS)", mpp_frame_init(&frame));
    mpp_frame_set_width(frame, w); mpp_frame_set_height(frame, h);
    mpp_frame_set_hor_stride(frame, w); mpp_frame_set_ver_stride(frame, h);
    mpp_frame_set_fmt(frame, MPP_FMT_YUV420SP);
    mpp_frame_set_eos(frame, 1);
    (void)mpi->encode_put_frame(ctx, frame);
    mpp_frame_deinit(&frame); frame = NULL;
    while (1) {
        size_t len;
        uint8_t *out_ptr;
        CHECK("mpp_packet_init_with_buffer(EOS)", mpp_packet_init_with_buffer(&packet, pkt_buf));
        ret = mpi->encode_get_packet(ctx, &packet);
        if (ret) { mpp_packet_deinit(&packet); packet = NULL; break; }
        out_ptr = mpp_packet_get_pos(packet);
        len = mpp_packet_get_length(packet);
        if (len) (void)emit_pkt(out_dir, keep, idx, 1, now_us(), NULL, 0, out_ptr, len);
        mpp_packet_deinit(&packet); packet = NULL;
        if (idx >= 0) { idx++; break; }   /* 有 eos 就停 ✓ */
    }

    t1 = now_us();
    /* ⚠️ 这两个数**都要用 int64**（µs 塞进 int 会溢出 ⇒ 印出一个看着合理的假数 ✗
     *    —— 🧪 2026-12-17 第一版就这么印了个 "首帧延迟 316982 ms" ✗） */
    fprintf(stderr, "✅ 编完 %d 帧 · 全程 %.1f fps · ⭐ 每帧**工作** %.2f ms（拷贝+编码+写出，⛔ 不含等帧）\n",
            idx, idx * 1e6 / (double)(t1 - t0),
            idx > 0 ? (double)work_us / 1000.0 / idx : 0.0);
    ret = 0;

OUT:
    if (packet) mpp_packet_deinit(&packet);
    if (frame)  mpp_frame_deinit(&frame);
    /* ⚠️⚠️ **顺序**（🧪 2026-12-17 撞的）：必须**先销毁编码器**、再解 cfg、最后 put 缓冲 ——
     *   反过来（先 put 缓冲、后 destroy）⇒ 编码器还握着那两块 ⇒ MPP 退出时打
     *   `mpp_buffer_service_deinit cleaning leaked buffer` ✗（看着像"我们泄漏了"，其实是顺序错了 ✓） */
    if (mpi && ctx) mpp_destroy(ctx);
    if (cfg)    mpp_enc_cfg_deinit(cfg);
    if (frm_buf) mpp_buffer_put(frm_buf);
    if (pkt_buf) mpp_buffer_put(pkt_buf);
    if (grp)    mpp_buffer_group_put(grp);
    free(in);
    return ret;
}
