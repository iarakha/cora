// Spike probe for T-006 (per-tab memory/CPU), T-007 (certificate detail, network checks),
// T-008 (password capture/fill in an isolated content world). Scratch code, not part of Lethe.
import AppKit
import WebKit
import Network
import Security
import Darwin

let args = CommandLine.arguments
let httpPort = args[1], tlsPort = args[2]
func log(_ s: String) { print("PROBE " + s); fflush(stdout) }

func rusage(_ pid: pid_t) -> (foot: UInt64, cpuNs: UInt64)? {
    var info = rusage_info_v4()
    let r = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
    }
    if r != 0 { return nil }
    // ri_user_time/ri_system_time are mach absolute units on Apple Silicon.
    var tb = mach_timebase_info(); mach_timebase_info(&tb)
    let ns = (info.ri_user_time + info.ri_system_time) * UInt64(tb.numer) / UInt64(tb.denom)
    return (info.ri_phys_footprint, ns)
}
func pidOf(_ w: WKWebView) -> pid_t {
    (w.value(forKey: "_webProcessIdentifier") as? NSNumber)?.int32Value ?? -1
}

final class Handler: NSObject, WKScriptMessageHandler {
    func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
        let body = (m.body as? [String: Any])?.map { "\($0.key)=\($0.value)" }.sorted().joined(separator: " ") ?? "\(m.body)"
        log("T008 isolated-handler got=\(body) world=\(m.world.name ?? "page")")
    }
}

final class Nav: NSObject, WKNavigationDelegate {
    var onFinish: [ObjectIdentifier: () -> Void] = [:]
    func webView(_ w: WKWebView, didFinish n: WKNavigation!) { onFinish.removeValue(forKey: ObjectIdentifier(w))?() }
    func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) {
        let ns = e as NSError
        log("T007 fail domain=\(ns.domain) code=\(ns.code)")
        guard let trustAny = ns.userInfo[NSURLErrorFailingURLPeerTrustErrorKey] else { log("T007 no peer trust in userInfo"); return }
        let trust = trustAny as! SecTrust
        var cfErr: CFError?
        let ok = SecTrustEvaluateWithError(trust, &cfErr)
        let ec = cfErr.map { CFErrorGetCode($0) } ?? 0
        log("T007 trust ok=\(ok) errCode=\(ec) desc=\(cfErr.map { CFErrorCopyDescription($0) as String } ?? "-")")
        let chain = (SecTrustCopyCertificateChain(trust) as? [SecCertificate]) ?? []
        for (i, c) in chain.enumerated() {
            let subj = SecCertificateCopySubjectSummary(c) as String? ?? "?"
            let keys = [kSecOIDX509V1IssuerName, kSecOIDX509V1ValidityNotAfter, kSecOIDX509V1ValidityNotBefore] as CFArray
            let vals = SecCertificateCopyValues(c, keys, nil) as? [String: [String: Any]] ?? [:]
            let notAfter = (vals[kSecOIDX509V1ValidityNotAfter as String]?["value"] as? NSNumber).map { Date(timeIntervalSinceReferenceDate: $0.doubleValue) }
            let issuer = (vals[kSecOIDX509V1IssuerName as String]?["value"] as? [[String: Any]])?.compactMap { $0["value"] as? String }.joined(separator: ", ") ?? "?"
            log("T007 cert[\(i)] subject=\(subj) issuer=\(issuer) notAfter=\(notAfter.map { "\($0)" } ?? "?")")
        }
        if let props = SecTrustCopyProperties(trust) as? [[String: Any]] {
            log("T007 trustProperties=\(props.map { "\($0["type"] ?? "")" + ":" + "\($0["value"] ?? "")" })")
        }
        onFinish.removeValue(forKey: ObjectIdentifier(w))?()
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let win = NSWindow(contentRect: NSRect(x: -3000, y: 0, width: 800, height: 600), styleMask: [.borderless], backing: .buffered, defer: false)
let nav = Nav()
let handler = Handler()
let pool = WKProcessPool()

func makeView(isolatedPw: Bool = false) -> WKWebView {
    let cfg = WKWebViewConfiguration()
    cfg.processPool = pool
    if isolatedPw {
        let world = WKContentWorld.world(name: "lethe-pw")
        cfg.userContentController.add(handler, contentWorld: world, name: "lethePw")
        let src = """
        document.addEventListener('submit', (e) => {
          const f = e.target; const u = f.querySelector('input[type=email],input[type=text]'); const p = f.querySelector('input[type=password]');
          if (p) window.webkit.messageHandlers.lethePw.postMessage({host: location.host, user: u ? u.value : '', pwLen: p.value.length});
          e.preventDefault();
        }, true);
        """
        cfg.userContentController.addUserScript(WKUserScript(source: src, injectionTime: .atDocumentEnd, forMainFrameOnly: false, in: world))
    }
    let w = WKWebView(frame: NSRect(x: 0, y: 0, width: 800, height: 600), configuration: cfg)
    w.navigationDelegate = nav
    win.contentView?.addSubview(w)
    return w
}
func load(_ w: WKWebView, _ url: String, then: @escaping () -> Void) {
    nav.onFinish[ObjectIdentifier(w)] = then
    w.load(URLRequest(url: URL(string: url)!))
}

// ---- T-007 network checks without extra permissions ----
func networkChecks(done: @escaping () -> Void) {
    let mon = NWPathMonitor()
    mon.pathUpdateHandler = { p in
        let kinds = [NWInterface.InterfaceType.wifi, .wiredEthernet, .cellular, .loopback, .other].filter { p.usesInterfaceType($0) }
        log("T007 path status=\(p.status) interfaces=\(kinds) expensive=\(p.isExpensive) constrained=\(p.isConstrained) dns=\(p.supportsDNS)")
        mon.cancel()
        let proxies = CFNetworkCopySystemProxySettings()?.takeRetainedValue() as? [String: Any] ?? [:]
        let flags = proxies.filter { $0.key.hasSuffix("Enable") || $0.key.contains("PAC") }.map { "\($0.key)=\($0.value)" }.sorted()
        log("T007 proxy keys=\(flags)")
        for host in ["localhost", "nonexistent.invalid"] {
            var res: UnsafeMutablePointer<addrinfo>?
            let rc = getaddrinfo(host, nil, nil, &res)
            log("T007 dns host=\(host) rc=\(rc) \(rc == 0 ? "ok" : String(cString: gai_strerror(rc)))")
            if res != nil { freeaddrinfo(res) }
        }
        DispatchQueue.main.async { done() }
    }
    mon.start(queue: .global())
}

// ---- run ----
let a = makeView(), b = makeView(), c = makeView(), pw = makeView(isolatedPw: true), tls = makeView()
let page = "http://127.0.0.1:\(httpPort)/page.html"
load(a, page) {
  load(b, "http://localhost:\(httpPort)/page.html") {
    load(c, page) {
      let views = [("A 127.0.0.1", a), ("B localhost", b), ("C 127.0.0.1 again", c)]
      for (n, v) in views { let p = pidOf(v); log("T006 view=\(n) pid=\(p) rusage=\(rusage(p).map { "foot=\($0.foot / 1_048_576)MB cpu=\($0.cpuNs / 1_000_000)ms" } ?? "nil")") }
      // Burn CPU in A only, then compare CPU deltas.
      let before = views.map { rusage(pidOf($0.1))?.cpuNs ?? 0 }
      a.evaluateJavaScript("(() => { const t = Date.now(); let x = 0; while (Date.now() - t < 1500) { x += Math.sqrt(x + 1); } return x > 0; })()") { _, _ in
        let after = views.map { rusage(pidOf($0.1))?.cpuNs ?? 0 }
        for (i, (n, _)) in views.enumerated() { log("T006 cpuDelta view=\(n) ms=\((after[i] &- before[i]) / 1_000_000)") }
        log("T006 ownPid=\(getpid()) sameUid rusage of a=\(rusage(pidOf(a)) != nil)")
        load(pw, page) {
          pw.evaluateJavaScript("typeof (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.lethePw)") { r, e in
            log("T008 page-world sees handler type=\(String(describing: r)) err=\(String(describing: e))")
            let world = WKContentWorld.world(name: "lethe-pw")
            pw.evaluateJavaScript("document.querySelector('#u').value='user@example.test'; document.querySelector('#p').value='probe-not-real'; document.querySelector('form').requestSubmit(); 'filled'", in: nil, in: world) { r2 in
              log("T008 fill-in-isolated-world result=\(r2)")
              pw.evaluateJavaScript("document.querySelector('#u').value") { v, _ in
                log("T008 page-world reads username=\(String(describing: v))")
                load(tls, "https://127.0.0.1:\(tlsPort)/") {
                  networkChecks { log("DONE"); exit(0) }
                }
              }
            }
          }
        }
      }
    }
  }
}
DispatchQueue.main.asyncAfter(deadline: .now() + 40) { log("TIMEOUT"); exit(2) }
app.run()
