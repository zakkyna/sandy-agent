// What Sandy makes PDF files and pictures with: WebKit lays out an HTML page or
// an SVG drawing. It runs inside its own confinement (crates/host/src/tools/maker.sb).
// usage: sandy-maker <job folder> <page .html|.svg> <output .pdf|.png> <A4|Letter> <portrait|landscape> <png width>
// The page is read from where it lies, but every address in it is a path of the
// job folder. On success one line of JSON goes to the standard output.
import AppKit
import WebKit
import PDFKit

func fail(_ m: String, _ code: Int32 = 1) -> Never { FileHandle.standardError.write((m + "\n").data(using: .utf8)!); exit(code) }

typealias SetDaemon = @convention(c) (UInt8) -> Int32
if let f = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "SetApplicationIsDaemon") {
    _ = unsafeBitCast(f, to: SetDaemon.self)(1)
}

let a = CommandLine.arguments
if a.count != 7 { fail("usage: sandy-maker <job> <input> <output> <A4|Letter> <portrait|landscape> <width>", 2) }
func real(_ p: String) -> String? { guard let r = realpath(p, nil) else { return nil }; defer { free(r) }; return String(cString: r) }
func jobFolder() -> String { guard let r = real(a[1]) else { fail("no job folder", 2) }; return r }
let job = jobFolder()
guard let input = real(a[2]) else { fail("no page", 2) }
let out = URL(fileURLWithPath: a[3])
var paper = a[4] == "Letter" ? NSSize(width: 612, height: 792) : NSSize(width: 595, height: 842)
if a[5] == "landscape" { paper = NSSize(width: paper.height, height: paper.width) }
let png = out.pathExtension.lowercased() == "png"
let margin: CGFloat = 40
// Printing lays a page out 1.25 times as wide as the paper is, then shrinks it.
let shrink: CGFloat = 1.25
let width = png ? CGFloat(min(max(Int(a[6]) ?? 1200, 100), 3000)) : ((paper.width - 2 * margin) * shrink).rounded(.down)
let maxHeight: CGFloat = 8000
let maxPages = 200
if let n = try? FileManager.default.attributesOfItem(atPath: input)[.size] as? Int, n > 5_000_000 { fail("the page is too large", 3) }
func contents() -> Data { guard let d = FileManager.default.contents(atPath: input) else { fail("the page could not be read", 2) }; return d }
let source = contents()
let svg = input.lowercased().hasSuffix(".svg")

let csp = "default-src 'none'; img-src sandy-doc: data:; style-src sandy-doc: data: 'unsafe-inline'; font-src sandy-doc: data:; base-uri 'none'; form-action 'none'; frame-src 'none'; object-src 'none'"
let types = ["html": "text/html", "htm": "text/html", "css": "text/css", "svg": "image/svg+xml", "png": "image/png", "jpg": "image/jpeg", "jpeg": "image/jpeg", "gif": "image/gif", "webp": "image/webp", "heic": "image/heic", "ttf": "font/ttf", "otf": "font/otf", "woff": "font/woff", "woff2": "font/woff2"]
var refused = [String]()
func refuse(_ address: String) {
    let a = String(address.replacingOccurrences(of: "sandy-doc://job/", with: "").prefix(120))
    if refused.count < 20, !refused.contains(a) { refused.append(a) }
}

final class Files: NSObject, WKURLSchemeHandler {
    var total = 0, count = 0
    var stopped = Set<ObjectIdentifier>()
    func webView(_ w: WKWebView, start task: WKURLSchemeTask) {
        let url = task.request.url!
        var body: Data? = nil
        var type = types[url.pathExtension.lowercased()] ?? ""
        count += 1
        if url.path == "/__page__" {
            // An SVG drawing is shown as a picture as wide as the page.
            body = svg ? Data("<!doctype html><meta charset=utf-8><body style='margin:0'><img src='sandy-doc://job/__input__' style='width:100%;height:auto;display:block'>".utf8) : source
            type = "text/html"
        } else if url.path == "/__input__", svg {
            body = source
            type = "image/svg+xml"
        } else if url.host == "job", !url.pathComponents.contains(".."), count <= 600, !type.isEmpty,
           let p = real(job + url.path), p.hasPrefix(job + "/") {
            var st = stat()
            if stat(p, &st) == 0, (st.st_mode & S_IFMT) == S_IFREG, st.st_nlink == 1, st.st_size <= 30_000_000, total + Int(st.st_size) <= 120_000_000,
               let d = FileManager.default.contents(atPath: p) { body = d; total += d.count }
        }
        guard let data = body else {
            refuse(url.absoluteString)
            task.didFailWithError(URLError(.fileDoesNotExist)); return
        }
        var h = ["Content-Type": type, "Content-Length": String(data.count), "Content-Security-Policy": csp, "X-DNS-Prefetch-Control": "off"]
        if type.hasPrefix("text/") { h["Content-Type"] = type + "; charset=utf-8" }
        task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: h)!)
        task.didReceive(data)
        task.didFinish()
    }
    func webView(_ w: WKWebView, stop task: WKURLSchemeTask) {}
}

// WebKit does not repeat a table's head on the next page, so the helper cuts a
// long table into one table per page, each with the head. The page's own
// scripts are off; this one is the helper's and runs in a world of its own.
let paginate = """
(H => {
  let shift = 0;
  // Whatever the page forgot: no row, picture or figure is cut in two.
  const rule = document.createElement('style');
  rule.textContent = 'tr, img, figure, svg { break-inside: avoid; page-break-inside: avoid }';
  (document.head || document.documentElement).appendChild(rule);
  for (const t of Array.from(document.querySelectorAll('table'))) {
    const head = t.tHead;
    if (!head || t.parentElement.closest('table') || t.querySelector('[rowspan]:not([rowspan="1"]), table')) continue;
    const rows = Array.from(t.tBodies).flatMap(b => Array.from(b.rows));
    if (!rows.length || rows.length > 5000) continue;
    const at = e => { const r = e.getBoundingClientRect(); return [r.top + scrollY + shift, r.bottom + scrollY + shift]; };
    const headHeight = head.getBoundingClientRect().height;
    let [top] = at(t), end = (Math.floor(top / H) + 1) * H;
    if (at(rows[0])[1] > end - 2) {
      // The table starts on the next page, and the headings above it with it.
      let first = t;
      while (first.previousElementSibling && /^H[1-6]$/.test(first.previousElementSibling.tagName)) first = first.previousElementSibling;
      shift += end - at(first)[0];
      first.style.breakBefore = first.style.pageBreakBefore = 'page';
      end += H;
    }
    const cuts = [];
    let added = 0;
    for (let i = 1; i < rows.length; i++) {
      let [a, b] = at(rows[i]);
      if (b + added > end - 2) { cuts.push(i); added += end + headHeight - (a + added); end += H; }
    }
    // The repeated heads will be real elements; only the page gaps are not.
    shift += added - cuts.length * headHeight;
    if (!cuts.length) continue;
    const widths = Array.from(head.rows[0].cells, c => [c.getBoundingClientRect().width, c.colSpan]);
    const cols = document.createElement('colgroup');
    for (const [w, n] of widths) for (let k = 0; k < n; k++) { const c = document.createElement('col'); c.style.width = (w / n) + 'px'; cols.appendChild(c); }
    t.querySelectorAll('colgroup').forEach(c => c.remove());
    t.style.width = t.getBoundingClientRect().width + 'px';
    t.style.tableLayout = 'fixed';
    t.insertBefore(cols, t.firstChild);
    let last = t;
    cuts.forEach((from, k) => {
      const part = t.cloneNode(false);
      part.removeAttribute('id');
      part.style.breakBefore = part.style.pageBreakBefore = 'page';
      part.style.marginTop = '0';
      part.appendChild(cols.cloneNode(true));
      part.appendChild(head.cloneNode(true));
      const body = document.createElement('tbody');
      rows.slice(from, cuts[k + 1] ?? rows.length).forEach(r => body.appendChild(r));
      part.appendChild(body);
      if (k === cuts.length - 1 && t.tFoot) part.appendChild(t.tFoot);
      last.style.marginBottom = '0';
      last.after(part);
      last = part;
    });
  }
  return 1;
})
"""

// The pages are laid out by WebKit's processes, which are not children of the
// helper, so the program that started it cannot see how much they take.
let memoryLimit: UInt64 = 2_000_000_000
func footprint(_ pid: pid_t) -> UInt64? {
    var u = rusage_info_v2()
    let r = withUnsafeMutablePointer(to: &u) { $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V2, $0) } }
    return r == 0 ? u.ri_phys_footprint : nil
}
// Which of WebKit's processes can be watched, by the name it is asked under.
func watch(_ web: WKWebView) -> [String] {
    var total = footprint(getpid()) ?? 0
    var watched = [String]()
    for (name, key) in [("page", "_webProcessIdentifier"), ("graphics", "_gpuProcessIdentifier")] where web.responds(to: NSSelectorFromString(key)) {
        if let n = web.value(forKey: key) as? NSNumber, n.int32Value > 0, let size = footprint(n.int32Value) { total += size; watched.append(name) }
    }
    if total > memoryLimit { fail("the page needs too much memory", 3) }
    return watched
}

// What the page asks the internet for is stopped before anything here hears of
// it, so it is read from the page itself, to be said. This script is the
// helper's and runs in a world of its own; the page's scripts are off.
let outside = #"""
(() => {
  const found = [];
  const see = a => { if (a && /^(https?:|ftp:|file:|wss?:|\/\/)/i.test(a.trim())) found.push(a.trim()); };
  for (const e of document.querySelectorAll('img, image, source, video, audio, input, iframe, frame, object, embed, script, link[rel~=stylesheet]')) {
    for (const name of e.matches('link, image') ? ['href', 'xlink:href'] : ['src', 'data', 'poster']) see(e.getAttribute(name));
    for (const part of (e.getAttribute('srcset') || '').split(',')) see(part.trim().split(' ')[0]);
  }
  const styles = Array.from(document.querySelectorAll('style'), e => e.textContent).concat(Array.from(document.querySelectorAll('[style]'), e => e.getAttribute('style')));
  for (const s of styles) for (const m of s.matchAll(/(?:url\(|@import)\s*['"]?([^'")\s;]+)/g)) see(m[1]);
  return found;
})()
"""#


// Whether nothing shows on a page.
func white(_ page: PDFPage) -> Bool {
    let box = page.bounds(for: .mediaBox)
    let (w, h) = (Int(box.width / 2), Int(box.height / 2))
    guard let g = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue), let data = g.data else { return false }
    g.setFillColor(gray: 1, alpha: 1); g.fill(CGRect(x: 0, y: 0, width: w, height: h))
    g.scaleBy(x: 0.5, y: 0.5)
    page.draw(with: .mediaBox, to: g)
    let p = data.bindMemory(to: UInt8.self, capacity: w * h)
    return (0..<w * h).allSatisfy { p[$0] >= 250 }
}

final class Maker: NSObject, WKNavigationDelegate, WKUIDelegate {
    var web: WKWebView!, window: NSWindow!
    let files = Files()
    var first = true, finished = false
    var timer: DispatchSourceTimer?
    func start() {
        // Not on the main thread, which printing keeps busy for long.
        let rules = #"[{"trigger":{"url-filter":".*"},"action":{"type":"block"}},{"trigger":{"url-filter":"^sandy-doc:"},"action":{"type":"ignore-previous-rules"}},{"trigger":{"url-filter":"^data:"},"action":{"type":"ignore-previous-rules"}}]"#
        let store = URL(fileURLWithPath: ProcessInfo.processInfo.environment["TMPDIR"] ?? NSTemporaryDirectory()).appendingPathComponent("rules")
        guard let rs = WKContentRuleListStore(url: store) else { fail("no rule store") }
        rs.compileContentRuleList(forIdentifier: "offline", encodedContentRuleList: rules) { list, error in
            guard let list = list else { fail("no network rule: \(String(describing: error))") }
            let c = WKWebViewConfiguration()
            let data = WKWebsiteDataStore.nonPersistent()
            if #available(macOS 14.0, *) {
                // Whatever still gets to the network process goes to a closed port.
                var p = ProxyConfiguration(httpCONNECTProxy: .hostPort(host: "127.0.0.1", port: 9))
                p.allowFailover = false
                data.proxyConfigurations = [p]
            }
            c.websiteDataStore = data
            c.defaultWebpagePreferences.allowsContentJavaScript = false
            c.preferences.javaScriptCanOpenWindowsAutomatically = false
            c.mediaTypesRequiringUserActionForPlayback = .all
            c.userContentController.add(list)
            c.setURLSchemeHandler(self.files, forURLScheme: "sandy-doc")
            let frame = NSRect(x: 0, y: 0, width: width, height: png ? 100 : paper.height - 2 * margin)
            self.web = WKWebView(frame: frame, configuration: c)
            self.web.navigationDelegate = self
            self.web.uiDelegate = self
            self.window = NSWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
            self.window.contentView = self.web
            let t = DispatchSource.makeTimerSource(queue: .global())
            t.schedule(deadline: .now() + 0.1, repeating: 0.1)
            let watched = self.web!
            t.setEventHandler { _ = watch(watched) }
            t.resume(); self.timer = t
            self.web.load(URLRequest(url: URL(string: "sandy-doc://job/__page__")!))
        }
    }
    // Only the first page is ever shown: no refresh, no redirect, no frame, no link.
    func webView(_ w: WKWebView, decidePolicyFor n: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        if first, n.targetFrame?.isMainFrame == true, n.request.url?.scheme == "sandy-doc" { first = false; decisionHandler(.allow) }
        else { decisionHandler(.cancel) }
    }
    func webView(_ w: WKWebView, createWebViewWith c: WKWebViewConfiguration, for n: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? { nil }
    func webView(_ w: WKWebView, didReceive c: URLAuthenticationChallenge, completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) { completionHandler(.cancelAuthenticationChallenge, nil) }
    func webViewWebContentProcessDidTerminate(_ w: WKWebView) { fail("the page could not be laid out (it needed too much)", 3) }
    func webView(_ w: WKWebView, didFail n: WKNavigation!, withError e: Error) { fail("load: " + e.localizedDescription) }
    func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) { fail("load: " + e.localizedDescription) }
    func webView(_ w: WKWebView, didFinish n: WKNavigation!) {
        if finished { return }; finished = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
            self.web.evaluateJavaScript(outside, in: nil, in: .defaultClient) { r in
                if case .success(let v) = r, let found = v as? [String] { found.forEach(refuse) }
                self.measure()
            }
        }
    }
    func measure() {
        web.evaluateJavaScript("[Math.ceil(Math.max(document.documentElement.getBoundingClientRect().height, document.body ? document.body.scrollHeight : 0)), Math.ceil(document.documentElement.scrollWidth)]") { v, e in
            guard let n = v as? [NSNumber] else { fail("could not measure: \(String(describing: e))") }
            let height = CGFloat(n[0].doubleValue), wide = CGFloat(n[1].doubleValue)
            if png { self.picture(height, wide > width); return }
            let page = ((paper.height - 2 * margin) * shrink * max(1, wide / width)).rounded(.down)
            if wide > width * 3 { fail("too wide for the paper", 3) }
            if height > page * CGFloat(maxPages) { fail("too long: more than \(maxPages) pages", 3) }
            self.web.evaluateJavaScript(paginate + "(\(page))", in: nil, in: .defaultClient) { r in
                if case .failure(let e) = r { fail("pages: \(e.localizedDescription)") }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { self.paged() }
            }
        }
    }
    func done(_ info: [String: Any]) -> Never {
        var i = info; i["refused"] = refused; i["watched"] = watch(web)
        FileHandle.standardOutput.write(try! JSONSerialization.data(withJSONObject: i))
        exit(0)
    }
    func picture(_ content: CGFloat, _ wider: Bool) {
        let height = min(max(content, 1), min(maxHeight, 16_000_000 / width))
        window.setContentSize(NSSize(width: width, height: height))
        web.frame = NSRect(x: 0, y: 0, width: width, height: height)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
            let s = WKSnapshotConfiguration(); s.rect = NSRect(x: 0, y: 0, width: width, height: height)
            self.web.takeSnapshot(with: s) { image, error in
                guard let image = image, let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(width), pixelsHigh: Int(height), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
                      let g = NSGraphicsContext(bitmapImageRep: rep) else { fail("no picture: \(String(describing: error))") }
                NSGraphicsContext.current = g
                NSColor.white.setFill(); NSRect(x: 0, y: 0, width: width, height: height).fill()
                image.draw(in: NSRect(x: 0, y: 0, width: width, height: height))
                g.flushGraphics()
                var blank = true
                if let p = rep.bitmapData { for y in stride(from: 0, to: rep.pixelsHigh, by: 2) where blank { for x in stride(from: 0, to: rep.pixelsWide, by: 2) { let o = y * rep.bytesPerRow + x * 4; if p[o] < 250 || p[o + 1] < 250 || p[o + 2] < 250 { blank = false; break } } } }
                guard let data = rep.representation(using: .png, properties: [:]) else { fail("no picture") }
                do { try data.write(to: out) } catch { fail("write: \(error.localizedDescription)") }
                self.done(["width": Int(width), "height": Int(height), "cut": wider || content > height, "blank": blank])
            }
        }
    }
    func paged() {
        let info = NSPrintInfo(dictionary: [.jobDisposition: NSPrintInfo.JobDisposition.save, .jobSavingURL: out])
        info.paperSize = paper
        info.topMargin = margin; info.bottomMargin = margin; info.leftMargin = margin; info.rightMargin = margin
        info.horizontalPagination = .fit; info.verticalPagination = .automatic
        info.isHorizontallyCentered = false; info.isVerticallyCentered = false
        let op = web.printOperation(with: info)
        op.showsPrintPanel = false; op.showsProgressPanel = false
        op.view?.frame = NSRect(x: 0, y: 0, width: paper.width - 2 * margin, height: paper.height - 2 * margin)
        op.runModal(for: window, delegate: self, didRun: #selector(printed(_:success:context:)), contextInfo: nil)
    }
    @objc func printed(_ op: NSPrintOperation, success: Bool, context: UnsafeMutableRawPointer?) {
        guard success, let pdf = PDFDocument(url: out) else { fail("no PDF was made") }
        if pdf.pageCount > maxPages { try? FileManager.default.removeItem(at: out); fail("too long: more than \(maxPages) pages", 3) }
        done(["pages": pdf.pageCount, "width": Int(paper.width), "height": Int(paper.height), "blank": (0..<pdf.pageCount).allSatisfy { white(pdf.page(at: $0)!) }])
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let m = Maker(); m.start()
// Not on the main thread, which drawing can keep busy for ever. It also ends a
// helper whose program was killed.
DispatchQueue.global().asyncAfter(deadline: .now() + 30) { fail("took too long", 4) }
app.run()
