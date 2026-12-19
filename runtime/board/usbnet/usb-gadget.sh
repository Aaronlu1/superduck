#!/bin/sh
# 把 USB-C 那个口配成 **USB gadget 网卡** —— 这是"有线那条链路"。
#
#   usb-gadget.sh up      建起来（幂等：已经在就只补差的）
#   usb-gadget.sh down    拆掉（⭐ **可退**：出问题一条命令回原样）
#   usb-gadget.sh status  现在什么样
#
# ── 为什么要有它（和 WiFi 那条链路的关系）──────────────────────────
#   ⭐ **同一套 WebSocket 协议，跑在两个载体上**：
#        WiFi        `ws://192.168.71.63:8080/ws`
#        USB gadget  `ws://10.55.0.1:8080/ws`      ← 本脚本建的就是这条路
#   ⭐ 有线的好处：**没有 WiFi 的丢包和抖动**（🧪 WiFi 实测丢 0.8%、尾巴 63 ms～1 s），
#      而且**不烧射频的电**（合低功耗准则）。代价是**占一根线**。
#
# ── 内核支持（🧪 2026-12-03 在板上查过，都有，不用改内核）──────────
#   CONFIG_USB_GADGET=y · CONFIG_USB_CONFIGFS=y
#   CONFIG_USB_CONFIGFS_ECM/RNDIS/NCM = y · CONFIG_USB_DWC3_DUAL_ROLE=y
#   UDC: fcc00000.usb 在 · configfs 已挂载
#
# ── ⚠️ 宿主机认哪个功能（这一步**没法在板上验**）────────────────────
#   · **Windows** → 认 `rndis`（在盒驱动）· ⚠️ NCM 在新版 Windows 上更受支持，
#     但 RNDIS 兼容面更广 → **默认给 rndis + ecm 两个**，宿主机自己挑
#   · **Linux / macOS** → 认 `ecm`
#   如果宿主机犯糊涂（认成两个网卡 / 认不出来），用 USBNET_FUNCS 只留一个再试：
#        USBNET_FUNCS=rndis usb-gadget.sh down && USBNET_FUNCS=rndis usb-gadget.sh up
#
# ── ⚠️ 宿主机侧要手动配个 IP？⭐ **现在不用了**（[D-053] · 2026-12-16 用户拍的"甲"）──
#   🧪 原来：板上固定 **10.55.0.1/24**，宿主机那侧**手工**配 **10.55.0.2/24**（一次性）。
#      ⚠️ 而实测那条"一次性"是**假的** ✗ —— 每次 USB 重新枚举，Windows 就把它当**新网络**，
#      静态配置**不跟过来**（退回 APIPA ✗）⇒ 那根线**时断时续**，用户每次都以为"是不是没设置" ✗
#   ⭐ 现在（`USBNET_DHCP=1`，默认）：交给 **systemd-networkd** 管 `usb0` —— 地址 + **内置** DHCP server ✓
#      ⇒ ⭐ **宿主机零配置** ✓（插上线就自动拿到 10.55.0.2 ✓）
#   ⚠️ 当年那句"板上不做 DHCP（要常驻一个守护、费电 ✗）"**成立的前提是另起 dnsmasq/udhcpd** ✗ ——
#      🧪 而 **networkd 本来就 active** ✓（实测）⇒ 用它内置的 ⇒ **不新增任何守护** ✓、
#      而且**只在有载波时才有流量** ✓ ⇒ 与低功耗准则**不冲突** ✓
#   ⚠️ `USBNET_DHCP=0` 可以退回老行为（命令式配地址、宿主机手配 ✓）—— 留着兜底 ✓

set -eu

NAME=${USBNET_NAME:-radxa-usbnet}
G=/sys/kernel/config/usb_gadget/$NAME
IF=${USBNET_IF:-usb0}
CIDR=${USBNET_IP:-10.55.0.1/24}
FUNCS=${USBNET_FUNCS:-rndis}
#   ⚠️⚠️ **默认只给一个** —— 🧪 实测给两个（`rndis ecm`）会在板上出现**两张网卡**
#      （`usb0` + `usb1`），宿主机那边容易认糊涂。**一个功能 = 一张网卡**，干净。
#      换宿主机再换这个值：Windows → `rndis`（在盒驱动，兼容面最广）· Linux/macOS → `ecm`
# ⚠️ MAC 要**固定**：不然宿主机每次重插都当成一张新网卡（Windows 上尤其烦）
MAC_BASE=${USBNET_MAC:-02:11:22:33:44}
# ⭐⭐ **让 systemd-networkd 管这张网卡**（地址 + **内置** DHCP server）⇒ 宿主机【零配置】✓（[D-053]）
#    `1`（默认）= 交给 networkd（**板上发地址** ⇒ 宿主不用手配 ✓）
#    `0` = 老行为（命令式设地址 ⇒ 宿主机那侧自己配 10.55.0.2/24）
#   ⚠️ 为什么能这么干（🧪 2026-12-16 在板上验过）：**networkd 本来就 active** ✓ ⇒
#     用它**内置**的 DHCPServer **不新增任何守护** ✓ ⇒ ⭐ 当年那条"板上不发 DHCP（要常驻守护、费电 ✗）"
#     成立的前提是**另起 dnsmasq/udhcpd** ✗ —— 换成 networkd 就不成立了 ✓
DHCP=${USBNET_DHCP:-1}
#   ⭐ 池子给**一小段**（宿主机是唯一客户，一小段就够 ⇒ 换台电脑/换张卡也不会撞地址 ✓）
#   ⚠️ **未验证**：🧪 2026-12-16 第一次发出去时，宿主拿到的是 **10.55.0.169**（落在 networkd
#      **默认范围**里 ⇒ 说明当时那两行 `PoolStart/PoolEnd`（写成了一个"只有一个地址"的池 ✓）
#      **没生效** ✗ —— 现在改成一小段，⏳ 要**下一次续租/拔插**之后才看得出到底听不听 ✓
DHCP_POOL_START=${USBNET_DHCP_POOL_START:-10.55.0.2}
DHCP_POOL_END=${USBNET_DHCP_POOL_END:-10.55.0.10}
DHCP_POOL="$DHCP_POOL_START"          # ⚠️ 兜底那边要报"宿主机该配哪个"，用池子第一个 ✓
ADDR=${CIDR%%/*}
NETD_DIR=/run/systemd/network
NETD_FILE="$NETD_DIR/10-$IF.network"
# ⭐ **这台机器叫什么** —— 宿主机看到的 USB 三个身份串就用它。
#    值来自 `board/machine.conf` 的 `machine.name`，经卡里的版本戳传下来
#    （**一处写、多处读** ✓ · [D-049]）。
#   ⚠️⚠️ **变量名不能用 `NAME`** —— 上面第 34 行已经有一个 `NAME`（那是**USB 网卡名**）✗
#   ⚠️ 而且**从文件里取字段**、不是 `source` 它：source 会把那份文件里的 `NAME` 一起灌进来（同上 ✗）
BOARD_NAME=$(sed -n 's/^NAME *= *//p' /etc/radxa-platform-release 2>/dev/null | head -1 | tr -d '"')

say() { printf '    %s\n' "$*"; }
die() { printf '❌ %s\n' "$*" >&2; exit 1; }

[ -d /sys/kernel/config/usb_gadget ] || {
    mount -t configfs none /sys/kernel/config 2>/dev/null || true
    [ -d /sys/kernel/config/usb_gadget ] || die "没有 configfs/usb_gadget（内核没编？）"
}

udc_list() { ls /sys/class/udc 2>/dev/null; }

do_down() {
    if [ -d "$G" ]; then
        # ⚠️ 先解绑 UDC 再删目录：反过来会 EBUSY
        echo "" > "$G/UDC" 2>/dev/null || true
        # 删掉 config 里的软链（不删的话 rmdir 会失败）
        for l in "$G"/configs/*/*.*; do
            [ -L "$l" ] && rm -f "$l"
        done
        rmdir "$G"/configs/*/strings/*/ "$G"/configs/*/ "$G"/functions/*/ "$G"/strings/*/ "$G" 2>/dev/null || true
        say "拆掉了 $G"
    else
        say "本来就没有 $G"
    fi
    # ⚠️ 结尾必须是"一定成功"的语句：`set -e` 下 `A && B` 整体失败会**直接退出**
    ip link show "$IF" >/dev/null 2>&1 && ip addr flush dev "$IF" 2>/dev/null || true
    # ⭐ 顺手把那份**transient** 的 networkd 配置删掉（⛔ 别留一个"管着一张不存在的网卡"的配置 ✓）
    rm -f "$NETD_FILE" 2>/dev/null || true
    networkctl reload 2>/dev/null || true
    return 0
}

do_status() {
    if [ ! -d "$G" ]; then
        echo "    gadget：没建"
    else
        echo "    gadget：$G"
        echo "      UDC     = $(cat "$G/UDC" 2>/dev/null || echo '（没绑）')"
        echo "      功能    = $(ls "$G/functions" 2>/dev/null | tr '\n' ' ')"
        # ⭐ 顺带报一下"有没有在发地址"（[D-053]）—— 宿主机连不上时，第一眼看这一行 ✓
        echo "      DHCP    = $(networkctl status "$IF" 2>/dev/null | sed -n 's/^ *\(Offered DHCP leases.*\)$/\1/p' || true)"
        echo "      已挂载的= $(ls "$G/configs"/*/ 2>/dev/null | grep -v ':' | tr '\n' ' ')"
    fi
    echo "    接口 $IF：$(ip -br addr show "$IF" 2>/dev/null || echo '（没有）')"
    echo "    可用 UDC：$(udc_list | tr '\n' ' ')"
}

do_up() {
    mkdir -p "$G"
    echo 0x1d6b > "$G/idVendor"   # Linux Foundation
    echo 0x0104 > "$G/idProduct"  # Multifunction Composite Gadget
    echo 0x0100 > "$G/bcdDevice"
    echo 0x0200 > "$G/bcdUSB"

    mkdir -p "$G/strings/0x409"
    # ⭐ 三个身份串 = **这台机器的名字**（从上面那个 BOARD_NAME 来）——
    #    ⛔ 不再各写一份字面量（那三个值原先三处不一致：`radxa-zero3w` / `radxa_platform` / `radxa-platform`）
    #    ⚠️ 各自都留一个 `${…:-}` 覆盖位：消费者想区分（比如 manufacturer 写自己公司）不必改代码 ✓
    echo "${USBNET_SERIAL:-${BOARD_NAME:-radxa-zero3w}}"        > "$G/strings/0x409/serialnumber"
    echo "${USBNET_MFR:-${BOARD_NAME:-radxa_platform}}"         > "$G/strings/0x409/manufacturer"
    echo "${USBNET_PRODUCT:-${BOARD_NAME:-radxa-platform} net}" > "$G/strings/0x409/product"

    mkdir -p "$G/configs/c.1/strings/0x409"
    echo "net"  > "$G/configs/c.1/strings/0x409/configuration"
    echo 250    > "$G/configs/c.1/MaxPower"

    i=0
    for f in $FUNCS; do
        case "$f" in
            rndis) d="$G/functions/rndis.usb0" ;;
            ecm)   d="$G/functions/ecm.usb0" ;;
            ncm)   d="$G/functions/ncm.usb0" ;;
            *)     die "不认识的功能：$f（只认 rndis / ecm / ncm）" ;;
        esac
        mkdir -p "$d"
        # 板子这侧的 MAC（宿主那侧由它自己定）
        if [ -e "$d/dev_addr" ]; then
            printf '%s:%02x\n' "$MAC_BASE" "$((i + 1))" > "$d/dev_addr"
        fi
        # ⚠️ `set -e` 下条件为假会**直接退出** —— 所以 `&&` 之后要 `|| true`
        [ -e "$d/host_addr" ] && printf '%s:%02x\n' "$MAC_BASE" "$((i + 0x10))" > "$d/host_addr" || true
        ln -sfn "$d" "$G/configs/c.1/$(basename "$d")"
        # ⚠️ configfs 读出来带 NUL，`$( )` 会警告 → 洗掉再显示
        _mac=$(tr -d '\0' < "$d/dev_addr" 2>/dev/null || echo '—')
        say "功能 $f 加上了（MAC $_mac）"
        i=$((i + 1))
    done

    # ── 绑 UDC：这一步之后宿主机才会看到设备 ──
    udc=$(udc_list | head -1)
    [ -n "$udc" ] || die "没有可用的 UDC（USB 控制器没就绪？）"
    if [ "$(cat "$G/UDC" 2>/dev/null || true)" != "$udc" ]; then
        echo "$udc" > "$G/UDC"
        say "绑到 UDC $udc"
    fi

    # ── 给接口配 IP（⭐ DHCP=1 时由 **networkd** 配、并**发地址给宿主机** ✓）──
    # ⚠️ 接口名是 **内核按顺序起的**，不一定是 usb0 —— 等它出现，再认出来
    n=0
    while [ ! -e "/sys/class/net/$IF" ] && [ "$n" -lt 20 ]; do
        sleep 0.25; n=$((n + 1))
    done
    if [ -e "/sys/class/net/$IF" ]; then
        ip link set "$IF" up
        if [ "$DHCP" = 1 ]; then
            # ⭐ 写一份 **transient** 的 networkd 配置：`/run/systemd/network/` ——
            #    ⚠️ 为什么放 `/run` 而不是 `/etc`：⭐ **OTA 白名单**只允许
            #       `usr/local/**` · `etc/systemd/system` · `etc/udev/rules.d` … ——
            #       `/etc/systemd/network` 与 `/usr/lib/systemd/network` **都不在** ✗，
            #       而 `/run/systemd/network` **networkd 也会读** ✓（所以这条路 OTA 落得下去 ✓）
            install -d -m 755 "$NETD_DIR" 2>/dev/null || true
            cat > "$NETD_FILE" <<EOF
# ⭐ 由 board/usbnet/usb-gadget.sh 写（[D-053]）—— ⛔ 别手改；改脚本再重生成
#   为什么这么做：宿主机那侧**每次重新枚举都会掉静态 IP** ✗（详见 cmemory/16-待你验证.md）
[Match]
Name=$IF

[Network]
Address=$CIDR
DHCPServer=yes

[DHCPServer]
PoolStart=$DHCP_POOL_START
PoolEnd=$DHCP_POOL_END
EOF
            networkctl reload 2>/dev/null || systemctl reload systemd-networkd 2>/dev/null || true
            # ⭐ **等它真的配上**（⛔ 不等就是"看着配了、其实没人读" —— 见 01-准则那条 ✓）
            n=0
            while [ "$n" -lt 12 ]; do
                ip -4 addr show "$IF" 2>/dev/null | grep -q "inet $ADDR" && break
                sleep 0.25; n=$((n + 1))
            done
        fi
        # ⚠️⚠️ **兜底**：networkd 没接住（这份 systemd 没编 DHCP server / 没起来）⇒ 回到老办法 ✓
        #    ⛔ 不许"配了却没人读"：那条线上要是没地址，宿主机就**什么都连不上** ✗
        if ! ip -4 addr show "$IF" 2>/dev/null | grep -q "inet "; then
            ip addr replace "$CIDR" dev "$IF" 2>/dev/null || ip addr add "$CIDR" dev "$IF" 2>/dev/null || true
            say "⚠️ networkd 没接住 ⇒ 退回**命令式**配地址（宿主机那侧要自己配 ${DHCP_POOL}/24）"
        fi
        if [ "$DHCP" = 1 ] && networkctl status "$IF" 2>/dev/null | grep -q 'DHCPServer\|DHCP'; then
            say "$IF = $CIDR（⭐ 板上**发地址** ⇒ 宿主机那侧**不用配** ✓）"
        else
            say "$IF = $CIDR（宿主机那侧要自己配 ${DHCP_POOL}/24）"
        fi
    else
        say "⚠️ 接口 $IF 还没出现 —— 先插线（宿主机那边一认，它就有了）"
    fi
    if [ "$DHCP" = 1 ]; then
        say "好了。宿主机插上 USB-C 之后：**什么都不用配**（板上发 DHCP ✓），然后 ws://10.55.0.1:8080/ws"
    else
        say "好了。宿主机插上 USB-C 之后：配 ${DHCP_POOL}/24，然后 ws://10.55.0.1:8080/ws"
    fi
}

case "${1:-}" in
    up)     do_up ;;
    down)   do_down ;;
    status) do_status ;;
    *)      echo "用法：$0 up|down|status" >&2; exit 2 ;;
esac
