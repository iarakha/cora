#!/usr/bin/env python3
"""S6 loopback HTTPS fixture runner (non-GUI, fail-closed).

Isolated temp self-signed cert (127.0.0.1 SAN), TLS server on ephemeral port.
Positive control: client pinning ONLY this cert must read the marker (bounded).
Probe: client using Python's default CA configuration must be rejected; server records TLS alert.
No OS trust change. Exit: 0 PASS, 2 INCONCLUSIVE (control failed), 1 FAIL (marker reachable w/o pin).
--webkit-probe EXE [--probe-timeout SECS]: after Python control/probe finish, run `EXE cert URL MARKER`
(bounded, killed on timeout); report child exit/log and ONLY server TLS events seen during that interval.
Python control events are reported separately. Python verdict stays Python-only; child result never changes trust.
Child status (exit 0 PASS, 2 expected PARTIAL, 1 FAIL_OPEN, timeout/other/not-started = TIMEOUT/UNRECOGNIZED/NOT_STARTED)
is printed on its own line; with --webkit-probe, process exit is nonzero unless child is PASS/PARTIAL:
exit 1 = child FAIL_OPEN; exit 3 = any other child result (TIMEOUT, UNRECOGNIZED, NOT_STARTED).
Usage: s6_tls_fixture.py [--hold SECS]   (hold: keep server up and print URL for `s6_find_private cert URL MARKER`)
       s6_tls_fixture.py --selftest
"""
import argparse, http.client, json, os, socket, ssl, subprocess, sys, tempfile, threading, time

MARKER = "LETHE_S6_FIXTURE_MARKER"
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


CHILD = {0: "PASS", 2: "PARTIAL", 1: "FAIL_OPEN"}


def child_status(r):
    if not r.get("started"):
        return "NOT_STARTED"
    if r.get("timed_out"):
        return "TIMEOUT"
    return CHILD.get(r.get("exit"), "UNRECOGNIZED")


def run_probe(exe, srv, c, url, timeout):
    """Run bounded child; return exit/log plus only server events appended during its interval."""
    start = len(srv.events)
    log = os.path.join(os.path.dirname(c), "probe.log")
    r = {"exe": exe, "timeout": timeout}
    with open(log, "wb") as f:
        try:
            p = subprocess.Popen([exe, "cert", url, MARKER], stdout=f, stderr=subprocess.STDOUT)
        except OSError as e:
            r.update(started=False, error=f"{type(e).__name__}: {e}")
            p = None
        if p:
            try:
                r.update(started=True, exit=p.wait(timeout=timeout), timed_out=False)
            except subprocess.TimeoutExpired:
                p.kill()
                r.update(started=True, exit=p.wait(), timed_out=True)
    time.sleep(0.3)
    with open(log, "rb") as f:
        r["log_tail"] = f.read()[-4000:].decode(errors="replace")
    r["tls_events"] = list(srv.events[start:])
    r["status"] = child_status(r)
    return r


def run(hold=0.0, wk=None, probe_timeout=30.0):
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
            if wk:
                out["python_tls_events"] = list(srv.events)  # control+probe only; child not started yet
                out["webkit_probe"] = run_probe(wk, srv, c, out["url"], probe_timeout)
            print(json.dumps(out, indent=1))
            if hold and verdict == "PASS":
                print(f"HOLD {hold}s: s6_find_private cert {out['url']} {MARKER}", flush=True)
                time.sleep(hold)
                print(f"TLS EVENTS: {srv.events!r}", flush=True)
            print(f"S6 TLS FIXTURE VERDICT (Python only): {verdict}")
            code = {"PASS": 0, "INCONCLUSIVE": 2}.get(verdict, 1)
            if wk:
                st = out["webkit_probe"]["status"]
                print(f"S6 WEBKIT CHILD STATUS: {st}")
                if code == 0 and st not in ("PASS", "PARTIAL"):
                    code = 1 if st == "FAIL_OPEN" else 3
            return code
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
    # probe isolation: child gets only events after start; timeout kills; log captured.
    with tempfile.TemporaryDirectory() as d:
        c, k = make_cert(d)
        s = Server(c, k)
        try:
            fetch(s.port, ssl.create_default_context())  # python event, must not leak into child interval
            time.sleep(0.3)
            sh = os.path.join(d, "p.sh")
            open(sh, "w").write("#!/bin/sh\necho hi $2\nexit 3\n"); os.chmod(sh, 0o755)
            r = run_probe(sh, s, c, "u", 5)
            assert r["exit"] == 3 and "hi u" in r["log_tail"] and r["tls_events"] == [], r
            open(sh, "w").write("#!/bin/sh\nexec sleep 30\n")
            t = time.time(); r = run_probe(sh, s, c, "u", 1)
            assert r["timed_out"] and time.time() - t < 5, r
            assert not run_probe(os.path.join(d, "nope"), s, c, "u", 1)["started"]
        finally:
            s.close()
    # fake child exit statuses -> status mapping (no server needed beyond events list)
    class S: events = []
    with tempfile.TemporaryDirectory() as d:
        c = os.path.join(d, "c.pem"); sh = os.path.join(d, "p.sh")
        for body, want, to in [("exit 0", "PASS", 5), ("exit 2", "PARTIAL", 5), ("exit 1", "FAIL_OPEN", 5),
                               ("exit 7", "UNRECOGNIZED", 5), ("kill -9 $$", "UNRECOGNIZED", 5), ("exec sleep 30", "TIMEOUT", 1)]:
            open(sh, "w").write("#!/bin/sh\n" + body + "\n"); os.chmod(sh, 0o755)
            got = run_probe(sh, S, c, "u", to)["status"]
            assert got == want, (body, got)
        assert run_probe(os.path.join(d, "nope"), S, c, "u", 1)["status"] == "NOT_STARTED"
    print("selftest ok")


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description="S6 TLS fixture")
    ap.add_argument("--hold", type=float, default=0.0)
    ap.add_argument("--webkit-probe")
    ap.add_argument("--probe-timeout", type=float, default=30.0)
    ap.add_argument("--selftest", action="store_true")
    a = ap.parse_args()
    if a.selftest:
        selftest()
    else:
        if not 0 <= a.hold <= 120 or not 1 <= a.probe_timeout <= 120:
            ap.error("--hold 0..120, --probe-timeout 1..120")
        if a.webkit_probe and not os.access(a.webkit_probe, os.X_OK):
            ap.error("--webkit-probe not executable")
        sys.exit(run(a.hold, a.webkit_probe, a.probe_timeout))
