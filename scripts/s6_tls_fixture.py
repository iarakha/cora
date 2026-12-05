#!/usr/bin/env python3
"""S6 loopback HTTPS fixture runner (non-GUI, fail-closed).

Isolated temp self-signed cert (127.0.0.1 SAN), TLS server on ephemeral port.
Positive control: client pinning ONLY this cert must read the marker (bounded).
Probe: client using Python's default CA configuration must be rejected; server records TLS alert.
No OS trust change. Exit: 0 PASS, 2 INCONCLUSIVE (control failed), 1 FAIL (marker reachable w/o pin).
Usage: s6_tls_fixture.py [--hold SECS]   (hold: keep server up and print URL for `s6_find_private cert URL MARKER`)
       s6_tls_fixture.py --selftest
"""
import http.client, json, os, socket, ssl, subprocess, sys, tempfile, threading, time

MARKER = "CORA_S6_FIXTURE_MARKER"
TIMEOUT = 5.0


def make_cert(d):
    c, k = os.path.join(d, "c.pem"), os.path.join(d, "k.pem")
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", k, "-out", c,
                    "-days", "1", "-subj", "/CN=127.0.0.1", "-addext", "subjectAltName=IP:127.0.0.1"],
                   check=True, capture_output=True, timeout=30)
    return c, k


class Server:
    def __init__(self, c, k):
        self.ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self.ctx.load_cert_chain(c, k)
        self.sock = socket.socket()
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen(8)
        self.sock.settimeout(0.2)
        self.port = self.sock.getsockname()[1]
        self.events, self.stop = [], False
        threading.Thread(target=self.loop, daemon=True).start()

    def loop(self):
        while not self.stop:
            try:
                s, _ = self.sock.accept()
            except socket.timeout:
                continue
            except OSError:
                return
            threading.Thread(target=self.handle, args=(s,), daemon=True).start()

    def handle(self, s):
        s.settimeout(TIMEOUT)
        try:
            t = self.ctx.wrap_socket(s, server_side=True)
        except (ssl.SSLError, OSError) as e:
            self.events.append({"handshake": "failed", "alert": str(getattr(e, "reason", None) or e)})
            s.close()
            return
        try:
            t.recv(4096)
            body = f"<html><body>{MARKER}</body></html>".encode()
            t.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\nContent-Length: %d\r\n\r\n" % len(body) + body)
            self.events.append({"handshake": "ok"})
        except OSError as e:
            self.events.append({"handshake": "ok", "io_error": str(e)})
        finally:
            t.close()

    def close(self):
        self.stop = True
        self.sock.close()


def fetch(port, ctx):
    try:
        h = http.client.HTTPSConnection("127.0.0.1", port, timeout=TIMEOUT, context=ctx)
        h.request("GET", "/")
        return {"ok": True, "body_has_marker": MARKER in h.getresponse().read().decode()}
    except (ssl.SSLError, OSError, http.client.HTTPException) as e:
        return {"ok": False, "error": f"{type(e).__name__}: {e}"}


def run(hold=0.0):
    with tempfile.TemporaryDirectory(prefix="s6tls-") as d:
        c, k = make_cert(d)
        srv = Server(c, k)
        try:
            pinned = ssl.create_default_context(cafile=c)
            control = fetch(srv.port, pinned)
            probe = fetch(srv.port, ssl.create_default_context())
            time.sleep(0.3)
            alerts = [e["alert"] for e in srv.events if e.get("handshake") == "failed"]
            if not (control["ok"] and control.get("body_has_marker")):
                verdict = "INCONCLUSIVE"
            elif probe["ok"]:
                verdict = "FAIL"
            else:
                verdict = "PASS"
            out = {"url": f"https://127.0.0.1:{srv.port}/", "marker": MARKER, "control": control,
                   "probe": probe, "server_alerts": alerts, "verdict": verdict}
            print(json.dumps(out, indent=1))
            if hold and verdict == "PASS":
                print(f"HOLD {hold}s: s6_find_private cert {out['url']} {MARKER}", flush=True)
                time.sleep(hold)
                print(f"TLS EVENTS: {srv.events!r}", flush=True)
            print(f"S6 TLS FIXTURE VERDICT (Python only): {verdict}")
            return {"PASS": 0, "INCONCLUSIVE": 2}.get(verdict, 1)
        finally:
            srv.close()


def selftest():
    # fail-closed logic: unpinned client must be rejected, pinned must read marker.
    with tempfile.TemporaryDirectory() as d:
        c, k = make_cert(d)
        s = Server(c, k)
        try:
            assert fetch(s.port, ssl.create_default_context(cafile=c)).get("body_has_marker")
            assert not fetch(s.port, ssl.create_default_context())["ok"]
            # bounded: dead port fails fast, no hang
            t = time.time(); s2 = socket.socket(); s2.bind(("127.0.0.1", 0)); p = s2.getsockname()[1]; s2.close()
            assert not fetch(p, ssl.create_default_context())["ok"] and time.time() - t < TIMEOUT + 1
        finally:
            s.close()
    print("selftest ok")


if __name__ == "__main__":
    if "--selftest" in sys.argv:
        selftest()
    else:
        try:
            hold = float(sys.argv[2]) if len(sys.argv) == 3 and sys.argv[1] == "--hold" else 0.0
            if (len(sys.argv) != 1 and not (len(sys.argv) == 3 and sys.argv[1] == "--hold")) or not 0 <= hold <= 120:
                raise ValueError
        except ValueError:
            sys.exit("usage: s6_tls_fixture.py [--hold SECS (0..120) | --selftest]")
        sys.exit(run(hold))
