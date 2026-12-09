#!/usr/bin/env python3
"""NFR-PERF-01 start-time runner (docs/03 10.1). Bounded: N<=20, per-run timeout.

Cold = main_entry -> chrome_ready_ipc ms from LETHE_BENCH=1 stderr.
Cold label is NEVER automatic: operator must run `sudo purge` themselves before each run
and confirm at the prompt (needs a TTY). Without --cold, runs are labelled "warm".
Usage:
  scripts/s1_cold_start.py [--bin PATH] [--runs 5] [--timeout 15] [--cold] [--phases]
  scripts/s1_cold_start.py --ab [--content-wait 10]  # interleaved A=eager / B=LETHE_BENCH_DEFER_CONTENT=1
  scripts/s1_cold_start.py --parse LOGFILE   # parse saved stderr, no launch
  scripts/s1_cold_start.py --selftest        # non-GUI check
"""
import argparse, os, re, select, signal, statistics, subprocess, sys, time

MAX_RUNS = 20
LIMIT = {"cold": 1000.0, "warm": 500.0}  # ms, docs/03 10.1


def parse(text):
    """Return chrome-ready ms (since main entry) or None. Needs main_entry and chrome_ready_ipc."""
    ev = {}
    for ln in text.splitlines():
        if not ln.startswith("LETHE_BENCH event="):
            continue
        try:
            name = ln.split("event=", 1)[1].split()[0]
            ev.setdefault(name, float(ln.rsplit("ms=", 1)[1]))
        except (IndexError, ValueError):
            continue
    if "main_entry" in ev and "chrome_ready_ipc" in ev:
        return ev["chrome_ready_ipc"] - ev["main_entry"]
    return None


def events(text):
    """All complete LETHE_BENCH events in order: [(name, ms)]."""
    out = []
    for ln in text.splitlines():
        if ln.startswith("LETHE_BENCH event="):
            try:
                out.append((ln.split("event=", 1)[1].split()[0], float(ln.rsplit("ms=", 1)[1])))
            except (IndexError, ValueError):
                pass
    return out


def content_ms(text):
    """Content-pane page_finished ms, else None. Sidebar page_finished is NOT content."""
    m = re.search(r"^LETHE_BENCH event=page_finished pane=Content ms=([0-9.]+)$", text, re.M)
    return float(m.group(1)) if m else None


def p95(v):
    s = sorted(v)
    return s[min(len(s) - 1, -(-95 * len(s) // 100) - 1)]  # nearest-rank


def report(label, vals, planned):
    print(f"RESULT label={label} ok={len(vals)}/{planned} " + " ".join(f"{x:.1f}" for x in vals))
    if not vals:
        print("VERDICT NOT-PROVEN (no samples)")
        return 1
    lim = LIMIT[label]
    print(f"median={statistics.median(vals):.1f}ms p95={p95(vals):.1f}ms max={max(vals):.1f}ms limit={lim:.0f}ms")
    full = len(vals) == planned
    ok = full and max(vals) <= lim
    print("VERDICT " + ("PASS" if ok else "FAIL" if full else "NOT-PROVEN (failed runs)"))
    return 0 if ok else 1


def reap(p):
    """Terminate and wait; safe on any state."""
    try:
        if p.poll() is None:
            p.send_signal(signal.SIGTERM)
            try:
                p.wait(5)
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()
    finally:
        if p.stderr:
            p.stderr.close()


def collect(p, timeout, phases=None, content=None, content_wait=10.0):
    """Read p.stderr until chrome_ready_ipc, EOF or deadline (select: silent child can't hang us).
    content (list) opt-in: then keep reading up to content_wait s more for Content page_finished;
    append its ms (nothing if missing). Return value stays the chrome gate."""
    fd, buf, t_end = p.stderr.fileno(), b"", time.monotonic() + timeout
    done = re.compile(rb"event=chrome_ready_ipc[^\n]*\n")  # need full line: partial ms= would mis-parse
    c_set = False
    cdone = re.compile(rb"^LETHE_BENCH event=page_finished pane=Content ms=[0-9.]+\n", re.M)
    while True:
        if done.search(buf):
            if content is None or cdone.search(buf):
                break
            if not c_set:  # chrome gate passed: content gets its own bounded wait
                t_end, c_set = time.monotonic() + content_wait, True
        left = t_end - time.monotonic()
        if left <= 0 or not select.select([fd], [], [], left)[0]:
            break
        chunk = os.read(fd, 65536)
        if not chunk:
            break
        buf += chunk
    text = buf[:buf.rfind(b"\n") + 1].decode(errors="replace")  # drop unterminated tail
    if content is not None and (c := content_ms(text)) is not None:
        content.append(c)
    if phases is not None:
        phases.extend(events(text))
    return parse(text)


def run_once(binp, timeout, argv=None, phases=None, defer=False, content=None, content_wait=10.0):
    env = dict(os.environ, LETHE_BENCH="1")
    if defer:
        env["LETHE_BENCH_DEFER_CONTENT"] = "1"
    p = subprocess.Popen(argv or [binp], env=env, stderr=subprocess.PIPE, stdout=subprocess.DEVNULL)
    try:
        return collect(p, timeout, phases, content, content_wait)
    finally:
        reap(p)


def selftest():
    # silent child must hit timeout, not hang, and be reaped (test-owned subprocess)
    env = dict(os.environ, LETHE_BENCH="1")
    p = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"], env=env,
                         stderr=subprocess.PIPE, stdout=subprocess.DEVNULL)
    try:
        t = time.monotonic()
        assert collect(p, 1) is None and time.monotonic() - t < 3, "silent timeout"
    finally:
        reap(p)
    assert p.poll() is not None, "child not reaped"
    # partial output then silence: still times out
    code = ("import sys,time; sys.stderr.write('LETHE_BENCH event=main_entry pid=1 ms=0.0\\n');"
            "sys.stderr.flush(); time.sleep(60)")
    assert run_once(None, 1, [sys.executable, "-c", code]) is None
    code = ("import sys; sys.stderr.write('LETHE_BENCH event=main_entry pid=1 ms=0.0\\n"
            "LETHE_BENCH event=chrome_ready_ipc ms=5.5\\n')")
    assert run_once(None, 5, [sys.executable, "-c", code]) == 5.5
    # child splits number across writes: must not accept "ms=5" early
    code = ("import sys,time; w=sys.stderr; w.write('LETHE_BENCH event=main_entry pid=1 ms=0.0\\n"
            "LETHE_BENCH event=chrome_ready_ipc ms=5'); w.flush(); time.sleep(0.5); w.write('00.5\\n')")
    assert run_once(None, 5, [sys.executable, "-c", code]) == 500.5
    # unterminated line then EOF: rejected
    code = ("import sys; sys.stderr.write('LETHE_BENCH event=main_entry pid=1 ms=0.0\\n"
            "LETHE_BENCH event=chrome_ready_ipc ms=5')")
    assert run_once(None, 5, [sys.executable, "-c", code]) is None
    # phases opt-in: ordered, complete lines only, return value unchanged
    ph = []
    code = ("import sys; sys.stderr.write('LETHE_BENCH event=main_entry pid=1 ms=0.0\\nnoise\\n"
            "LETHE_BENCH event=x ms=2.0\\nLETHE_BENCH event=chrome_ready_ipc ms=5.5\\n')")
    assert run_once(None, 5, [sys.executable, "-c", code], ph) == 5.5
    assert ph == [("main_entry", 0.0), ("x", 2.0), ("chrome_ready_ipc", 5.5)], ph
    # content milestone: Sidebar page_finished ignored; late Content captured; missing stays independent
    base = "LETHE_BENCH event=main_entry pid=1 ms=0.0\nLETHE_BENCH event=chrome_ready_ipc ms=5.5\n"
    sb = "LETHE_BENCH event=page_finished pane=Sidebar ms=6.0\n"
    ct = "LETHE_BENCH event=page_finished pane=Content ms=9.5\n"
    def child(tail, delay=0):
        return [sys.executable, "-c", f"import sys,time; w=sys.stderr; w.write({base + sb!r}); w.flush(); "
                f"time.sleep({delay}); w.write({tail!r}); w.flush(); time.sleep(0.2)"]
    c = []
    assert run_once(None, 5, child(ct, 0.5), content=c, content_wait=3) == 5.5 and c == [9.5], c
    c = []
    t = time.monotonic()
    assert run_once(None, 5, child(""), content=c, content_wait=1) == 5.5 and c == [], c
    assert time.monotonic() - t < 4
    c = []  # default (content=None) unchanged: returns at chrome gate
    assert run_once(None, 5, child(ct)) == 5.5
    assert content_ms(base + sb) is None and content_ms(base + sb + ct) == 9.5
    log = "LETHE_BENCH event=main_entry pid=1 ms=0.0\nnoise\nLETHE_BENCH event=chrome_ready_ipc ms=812.5\n"
    assert parse(log) == 812.5
    assert parse("LETHE_BENCH event=main_entry pid=1 ms=0.0\n") is None
    assert parse("") is None
    assert p95([1, 2, 3, 4, 5]) == 5 and p95([7]) == 7
    assert report("cold", [900.0, 1000.0], 2) == 0
    assert report("cold", [900.0, 1001.0], 2) == 1
    assert report("warm", [100.0], 2) == 1
    print("selftest OK")


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--bin", default=os.environ.get("CARGO_TARGET_DIR", "target") + "/release/lethe-app")
    a.add_argument("--runs", type=int, default=5)
    a.add_argument("--timeout", type=float, default=15)
    a.add_argument("--cold", action="store_true")
    a.add_argument("--phases", action="store_true", help="print all LETHE_BENCH events per run")
    a.add_argument("--ab", action="store_true", help="interleave A=eager/B=deferred content; also record content page_finished")
    a.add_argument("--content-wait", type=float, default=10, help="--ab: extra s to wait for content page_finished")
    a.add_argument("--parse")
    a.add_argument("--selftest", action="store_true")
    a = a.parse_args()
    if a.selftest:
        return selftest()
    if a.parse:
        v = parse(open(a.parse).read())
        print("chrome_ready_ms=%s" % ("n/a" if v is None else f"{v:.1f}"))
        return 0 if v is not None else 1
    if not 1 <= a.runs <= MAX_RUNS:
        sys.exit(f"--runs must be 1..{MAX_RUNS}")
    if not os.access(a.bin, os.X_OK):
        sys.exit(f"missing {a.bin}: cargo build --release -p lethe-app")
    if a.cold and not (sys.stdin.isatty() and sys.stdout.isatty()):
        sys.exit("--cold needs an interactive operator (TTY) to confirm `sudo purge`")
    label, vals = ("cold" if a.cold else "warm"), []
    arms = {"A": ([], []), "B": ([], [])}  # arm -> (chrome ms, content ms), independent
    for i in range(1, a.runs + 1):
        arm = "AB"[(i - 1) % 2] if a.ab else None
        if subprocess.run(["pgrep", "-x", "lethe-app"], capture_output=True).returncode == 0:
            sys.exit("lethe-app already running; quit it first")
        if a.cold:
            input(f"run {i}/{a.runs}: Lethe quit; in another shell run `sudo purge`, then press Enter ")
            if subprocess.run(["pgrep", "-x", "lethe-app"], capture_output=True).returncode == 0:
                sys.exit("lethe-app started during prompt; quit it first")
        ph = [] if a.phases else None
        c = [] if a.ab else None
        v = run_once(a.bin, a.timeout, phases=ph, defer=arm == "B", content=c, content_wait=a.content_wait)
        print(f"run {i}: {'FAIL no chrome_ready' if v is None else f'{v:.1f} ms'} ({label})"
              + (f" arm={arm} content={'MISSING' if not c else f'{c[0]:.1f} ms'}" if a.ab else ""))
        if a.ab:
            if v is not None:
                arms[arm][0].append(v)
            arms[arm][1].extend(c)
        for n, ms in ph or []:
            print(f"  phase {n} {ms:.1f}")
        if v is not None:
            vals.append(v)
        time.sleep(1)
    if a.ab:
        status = 0
        for k, (ch, ct) in arms.items():
            n = len(range(1 if k == "A" else 2, a.runs + 1, 2))
            print(f"AB arm={k} defer={k == 'B'} n={n} chrome_ok={len(ch)} content_ok={len(ct)}"
                  + (f" content_median={statistics.median(ct):.1f}ms" if ct else ""))
            status |= report(label, ch, n)
        return status
    return report(label, vals, a.runs)


if __name__ == "__main__":
    sys.exit(main())
