#!/usr/bin/env python3
"""Fake FortiGate SSL VPN gateway for tests: HTTPS login, XML config and PPP over TLS.

Usage: gateway-falso.py <port> <cert.pem> <key.pem> <split|full> <server_ip> <client_ip>
Accepts user "maria" with password "segredo". Runs a real pppd for each tunnel.
"""
import os, pty, select, ssl, socket, struct, subprocess, sys, threading, tty

port, cert, key, mode, server_ip, client_ip = sys.argv[1:7]
net = server_ip.rsplit(".", 2)[0] + ".0.0"
split = f'<split-tunnel-info><addr ip="{net}" mask="255.255.0.0"/></split-tunnel-info>' if mode == "split" else ""
XML = (
    '<?xml version="1.0" encoding="utf-8"?><sslvpn-tunnel ver="2" dtls="0" patch="1">'
    f'<ipv4><dns ip="{server_ip}"/><dns domain="corp.test"/><assigned-addr ipv4="{client_ip}"/>{split}</ipv4></sslvpn-tunnel>'
)

FCS = []
for b in range(256):
    v = b
    for _ in range(8):
        v = (v >> 1) ^ 0x8408 if v & 1 else v >> 1
    FCS.append(v)


def fcs(data):
    v = 0xFFFF
    for b in data:
        v = (v >> 8) ^ FCS[(v ^ b) & 0xFF]
    return struct.pack("<H", v ^ 0xFFFF)


def hdlc(ppp):
    raw = b"\xff\x03" + ppp
    out = bytearray(b"\x7e")
    for b in raw + fcs(raw):
        out += bytes([0x7D, b ^ 0x20]) if b < 0x20 or b in (0x7D, 0x7E) else bytes([b])
    return bytes(out + b"\x7e")


def unhdlc(frame):
    out, esc = bytearray(), False
    for b in frame:
        if b == 0x7D:
            esc = True
        else:
            out.append(b ^ 0x20 if esc else b)
            esc = False
    data = bytes(out[:-2])
    return data[2:] if data[:2] == b"\xff\x03" else data


def tunnel(conn, buf):
    master, slave = pty.openpty()
    tty.setraw(slave)
    pppd = subprocess.Popen(
        ["pppd", os.ttyname(slave), "nodetach", "noauth", "local", "nodefaultroute", "noaccomp", "nopcomp",
         "noccp", "novj", "noipv6", "ipcp-accept-remote", f"169.254.2.1:{client_ip}", "mtu", "1354"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    from_ppp = b""
    try:
        while True:
            ready = [conn] if conn.pending() else select.select([conn, master], [], [], 5)[0]
            if conn in ready:
                data = conn.recv(65536)
                if not data:
                    return
                buf += data
            while len(buf) >= 6:
                total, magic, size = struct.unpack(">HHH", buf[:6])
                assert magic == 0x5050 and total == size + 6
                if len(buf) < total:
                    break
                packet, buf = buf[6:total], buf[total:]
                os.write(master, hdlc(packet[2:] if packet[:2] == b"\xff\x03" else packet))
            if master in ready:
                from_ppp += os.read(master, 65536)
                *frames, from_ppp = from_ppp.split(b"\x7e")
                for f in frames:
                    if len(f) > 4:
                        p = unhdlc(f)
                        conn.sendall(struct.pack(">HHH", len(p) + 6, 0x5050, len(p)) + p)
    except (OSError, AssertionError) as e:
        print("tunnel ended:", repr(e), flush=True)
    finally:
        pppd.terminate()
        os.close(slave)
        os.close(master)


def serve(raw, ctx):
    try:
        conn = ctx.wrap_socket(raw, server_side=True)
        buf = b""
        while True:
            while b"\r\n\r\n" not in buf:
                data = conn.recv(65536)
                if not data:
                    return
                buf += data
            head, buf = buf.split(b"\r\n\r\n", 1)
            text = head.decode("latin1")
            path = text.split(" ", 2)[1]
            size = next((int(l.split(":")[1]) for l in text.split("\r\n") if l.lower().startswith("content-length:")), 0)
            while len(buf) < size:
                buf += conn.recv(65536)
            body, buf = buf[:size].decode("latin1"), buf[size:]
            logged = "SVPNCOOKIE=teste" in text
            if path.startswith("/remote/sslvpn-tunnel") and logged:
                return tunnel(conn, buf)
            extra, status, reply = "", "200 OK", ""
            if path.startswith("/remote/logincheck"):
                ok = "username=maria" in body and "credential=segredo" in body
                extra = "Set-Cookie: SVPNCOOKIE=teste; path=/; secure\r\n" if ok else ""
                reply = "ret=1,redir=/remote/index" if ok else "ret=0,redir=/remote/login"
            elif not logged:
                status = "403 Forbidden"
            elif path.startswith("/remote/fortisslvpn_xml"):
                reply = XML
            conn.sendall(f"HTTP/1.1 {status}\r\n{extra}Content-Type: text/html\r\nContent-Length: {len(reply)}\r\n\r\n{reply}".encode())
    except (OSError, ssl.SSLError) as e:
        print("connection ended:", repr(e), flush=True)
    finally:
        raw.close()


ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.load_cert_chain(cert, key)
s = socket.create_server(("0.0.0.0", int(port)))
while True:
    c, _ = s.accept()
    threading.Thread(target=serve, args=(c, ctx), daemon=True).start()
