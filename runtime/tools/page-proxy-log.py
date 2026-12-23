#!/usr/bin/env python3
"""记账代理：把**每个请求的路径**写进一个文件，再原样转给后面的 webd。

⭐ 为什么需要它：webd 自己**不打印请求**（它是产品，不该为了工装改它 ✓）。
   而"两段各刷各的"这件事**只有"谁在什么时候请求了什么"能证明** ——
   页面里的数字在控制台里看不见，请求行才看得见 ✓

⚠️ 两件事是**故意**的（别当成 bug）：
  · `token=…` 一律**抹掉不记**（本轮规矩：⛔ 不打印令牌 ✓）
  · `/h264`（和 `/stream`）**短路**成一张空页 —— 因为那是**活区**（里面那个 MSE 播放器
    会一直轮询 ⇒ 无头 Chrome 的**虚拟时间不往前走** ⇒ 它永远不结束 ✗ 上一轮吃过这一口）
    ⚠️ 短路只影响"iframe 里装什么"，而"iframe 住在哪一段"由**单测**钉着 ✓

用法：proxy-log.py <日志文件> [端口]
"""
import socket
import sys
import threading

UP = ("127.0.0.1", 8080)
LOG = sys.argv[1] if len(sys.argv) > 1 else "/tmp/proxy.log"
PORT = int(sys.argv[2]) if len(sys.argv) > 2 else 8090

_lock = threading.Lock()

# ⛔ 这些路径是**活页面**（里面会自己轮询）⇒ 短路掉，不然 Chrome 的虚拟时间停住
LIVE_PATHS = ("/h264", "/stream", "/live", "/cam.mjpg")


def clean(path: str) -> str:
    """去掉 token=…（⛔ 不记令牌），别的参数原样留着（`part=chk` 要看的 ✓）"""
    p, _, q = path.partition("?")
    keep = [kv for kv in q.split("&") if kv and not kv.startswith("token=")]
    return p + ("?" + "&".join(keep) if keep else "")


def note(line: str) -> None:
    with _lock:
        with open(LOG, "a") as f:
            f.write(line + "\n")


def handle(c: socket.socket) -> None:
    try:
        req = c.recv(65536).decode("latin-1")
        first = req.split("\r\n", 1)[0]
        parts = first.split(" ")
        path = parts[1] if len(parts) >= 2 else first
        note(clean(path))
        if path.partition("?")[0] in LIVE_PATHS:
            body = b"<!doctype html><title>live-stub</title>"
            c.sendall(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n"
                b"Content-Length: " + str(len(body)).encode() + b"\r\nConnection: close\r\n\r\n" + body
            )
            return
        s = socket.create_connection(UP)
        s.sendall(req.encode("latin-1"))
        while True:
            b = s.recv(65536)
            if not b:
                break
            c.sendall(b)
        s.close()
    except Exception:
        pass
    finally:
        try:
            c.close()
        except Exception:
            pass


srv = socket.socket()
srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(("127.0.0.1", PORT))
srv.listen(64)
print(f"记账代理在 127.0.0.1:{PORT} → {UP[0]}:{UP[1]} · 账落 {LOG}", flush=True)
while True:
    conn, _ = srv.accept()
    threading.Thread(target=handle, args=(conn,), daemon=True).start()
