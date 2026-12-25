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
// The screen a picture is laid out for: what is sized by the window's height
// keeps this size however tall the picture becomes.
let screen: CGFloat = 800
if let n = try? FileManager.default.attributesOfItem(atPath: input)[.size] as? Int, n > 5_000_000 { fail("the page is too large", 3) }
func contents() -> Data { guard let d = FileManager.default.contents(atPath: input) else { fail("the page could not be read", 2) }; return d }
let source = contents()
let svg = input.lowercased().hasSuffix(".svg")

let csp = "default-src 'none'; img-src sandy-doc: data:; style-src sandy-doc: data: 'unsafe-inline'; font-src sandy-doc: data:; base-uri 'none'; form-action 'none'; frame-src 'none'; object-src 'none'"
let types = ["html": "text/html", "htm": "text/html", "css": "text/css", "svg": "image/svg+xml", "png": "image/png", "jpg": "image/jpeg", "jpeg": "image/jpeg", "gif": "image/gif", "webp": "image/webp", "heic": "image/heic", "tif": "image/tiff", "tiff": "image/tiff", "bmp": "image/bmp", "ttf": "font/ttf", "otf": "font/otf", "woff": "font/woff", "woff2": "font/woff2"]

// What was not loaded, each with why and what to change.
var refused = [String]()
var named = Set<String>()
func refuse(_ address: String, _ why: String) {
    let short = address.replacingOccurrences(of: "sandy-doc://job/", with: "").replacingOccurrences(of: "sandy-doc:", with: "")
    let a = String(short.prefix(120))
    if refused.count < 20, named.insert(a).inserted { refused.append("\(a): \(why)") }
}
let offline = "nothing from the internet loads; take it out, or use a file of this job"
let elsewhere = "only files of this job load, by their path such as attached/photo.jpg, and data: addresses"
func matches(_ pattern: String, _ text: String) -> [[String]] {
    let e = try! NSRegularExpression(pattern: pattern, options: [.caseInsensitive])
    return e.matches(in: text, range: NSRange(text.startIndex..., in: text)).map { m in
        (0..<m.numberOfRanges).map { Range(m.range(at: $0), in: text).map { String(text[$0]) } ?? "" }
    }
}
func decoded(_ d: Data) -> String {
    let wide = d.starts(with: [0xff, 0xfe]) || d.starts(with: [0xfe, 0xff])
    return String(data: d, encoding: wide ? .utf16 : .utf8) ?? String(decoding: d, as: UTF8.self)
}
// A drawing shown as a picture loads nothing at all, and a style sheet nothing
// from the internet. WebKit says neither, so the text is read for it.
func unloadable(_ text: String, drawing: Bool) {
    let pattern = #"(?:url\(|@import\s+(?!url\())\s*['"]?([^'")\s;<>]+)|<(?:(?:[\w-]+:)?(?:image|feImage|use)|\?xml-stylesheet)\b[^>]*?\s(?:xlink:)?href\s*=\s*["']([^"']*)"#
    for m in matches(pattern, text) {
        let a = m[1] + m[2]
        if a.isEmpty || a.hasPrefix("#") || a.lowercased().hasPrefix("data:") { continue }
        if !matches(#"^(https?:|ftp:|wss?:|//)"#, a).isEmpty { refuse(a, offline) }
        else if drawing { refuse(a, "a drawing in an .svg file cannot load other files; put the drawing inside your html as <svg>, where they load") }
    }
}

// Without a doctype WebKit lays a page out as browsers did long ago: the page is
// then always as tall as the window, and tables take their own size of text.
func standard(_ page: Data) -> Data {
    if page.starts(with: [0xff, 0xfe]) || page.starts(with: [0xfe, 0xff]) { return page }
    if !matches(#"\A\x{FEFF}?(?>\s+|<!--[\s\S]*?-->)*+<!doctype"#, String(decoding: page.prefix(20_000), as: UTF8.self)).isEmpty { return page }
    return Data("<!doctype html>".utf8) + (page.starts(with: [0xef, 0xbb, 0xbf]) ? page.dropFirst(3) : page)
}

final class Files: NSObject, WKURLSchemeHandler {
    var total = 0, count = 0
    // A file of the job, or why it is not given.
    func load(_ url: URL) -> (Data?, String, String) {
        guard url.host == "job" else { return (nil, "", elsewhere) }
        var path = url.path, p = real(job + path)
        // A # or ? in a file's name reads as the end of its address.
        if p == nil, url.query != nil || url.fragment != nil,
           let whole = String(url.absoluteString.dropFirst("sandy-doc://job".count)).removingPercentEncoding {
            path = whole; p = real(job + path)
        }
        if (path as NSString).pathComponents.contains("..") { return (nil, "", elsewhere) }
        let type = types[(path as NSString).pathExtension.lowercased()] ?? ""
        guard let file = p else { return (nil, type, "there is no such file in this job; look up its name with list_files") }
        var st = stat()
        guard file.hasPrefix(job + "/"), stat(file, &st) == 0 else { return (nil, type, elsewhere) }
        if (st.st_mode & S_IFMT) != S_IFREG || st.st_nlink != 1 { return (nil, type, "it is a folder or a link, not a file of its own") }
        if type.isEmpty { return (nil, type, "this kind of file cannot be shown in a page; pictures (.png .jpg .gif .webp .heic .tif .bmp .svg), .css and fonts can") }
        if count > 600 { return (nil, type, "a page loads at most 600 files; use fewer") }
        if st.st_size > 30_000_000 { return (nil, type, "larger than 30 MB; make a smaller copy with run_program and name that") }
        if total + Int(st.st_size) > 120_000_000 { return (nil, type, "the files of one page are over 120 MB together; make smaller copies with run_program") }
        guard let d = FileManager.default.contents(atPath: file) else { return (nil, type, "it could not be read") }
        total += d.count
        return (d, type, "")
    }
    func webView(_ w: WKWebView, start task: WKURLSchemeTask) {
        let url = task.request.url!
        var body: Data? = nil
        var type = "", why = ""
        count += 1
        if url.path == "/__page__" {
            // An SVG drawing is shown as a picture as wide as the page.
            body = svg ? Data("<!doctype html><meta charset=utf-8><body style='margin:0'><img src='sandy-doc://job/__input__' style='width:100%;height:auto;display:block'>".utf8) : standard(source)
            type = "text/html"
        } else if url.path == "/__input__", svg {
            body = source
            type = "image/svg+xml"
        } else {
            (body, type, why) = load(url)
        }
        guard let data = body else {
            refuse(url.absoluteString, why)
            task.didFailWithError(URLError(.fileDoesNotExist)); return
        }
        if type == "text/css" || type == "image/svg+xml" { unloadable(decoded(data), drawing: type == "image/svg+xml") }
        var h = ["Content-Type": type, "Content-Length": String(data.count), "Content-Security-Policy": csp, "X-DNS-Prefetch-Control": "off"]
        if type.hasPrefix("text/") { h["Content-Type"] = type + "; charset=utf-8" }
        task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: h)!)
        task.didReceive(data)
        task.didFinish()
    }
    func webView(_ w: WKWebView, stop task: WKURLSchemeTask) {}
}

// Where the printed pages end, WebKit does two things badly: it does not repeat
// a table's head, and inside a flex or grid box it cuts through pictures, lines
// and rows. The helper mends both before printing: it cuts a long table into one
// table per page, each with the head, and moves down what a page end would cut in
// a box. It can only know where page ends fall for what starts on the first page
// or on a page of its own, so anything else that needs this starts a new page.
// The page's own scripts are off; this one runs in a world of its own.
let paginate = """
(H => {
  let shift = 0;
  // Whatever the page forgot: no row, picture or figure is cut in two, and
  // colours behind text are printed.
  const rule = document.createElement('style');
  rule.textContent = 'tr, img, figure, svg { break-inside: avoid; page-break-inside: avoid } *, *::before, *::after { -webkit-print-color-adjust: exact !important; print-color-adjust: exact !important }';
  (document.head || document.documentElement).appendChild(rule);
  const boxed = e => /^(flex|grid)$/.test(getComputedStyle(e).display);
  const inBox = e => { for (let p = e.parentElement; p; p = p.parentElement) if (boxed(p)) return true; return false; };
  const at = e => { const r = e.getBoundingClientRect(); return [r.top + scrollY + shift, r.bottom + scrollY + shift]; };
  // Where the page that holds y ends.
  const after = y => (Math.floor((y + 1) / H) + 1) * H;
  // Starts an element, and the headings above it, on a new page.
  const turn = e => {
    let first = e;
    while (first.previousElementSibling && /^H[1-6]$/.test(first.previousElementSibling.tagName)) first = first.previousElementSibling;
    shift += after(at(e)[0]) - at(first)[0];
    first.style.breakBefore = first.style.pageBreakBefore = 'page';
  };
  // Inside a box: moves what lies side by side and would be cut down to the next
  // page, and looks inside what is taller than a page.
  const spread = box => {
    if (!(box instanceof HTMLElement) || box.tagName === 'TABLE') return;
    const rows = [];
    const inside = Array.from(box.children).filter(e => { const s = getComputedStyle(e); return e.getBoundingClientRect().height && !/absolute|fixed/.test(s.position) && s.display !== 'inline'; });
    for (const [e, top, bottom] of inside.map(e => [e, ...at(e)]).sort((a, b) => a[1] - b[1])) {
      const row = rows[rows.length - 1];
      if (row && top < row.end - 1) { row.all.push(e); row.end = Math.max(row.end, bottom); }
      else rows.push({ all: [e], end: bottom });
    }
    // Rows of a set height would take the margin out of what lies in them, so
    // each keeps its height by itself and the rows follow it.
    if (/grid/.test(getComputedStyle(box).display)) {
      inside.map(e => [e, e.getBoundingClientRect().height]).forEach(([e, h]) => { e.style.boxSizing = 'border-box'; e.style[h > H ? 'minHeight' : 'height'] = h + 'px'; });
      box.style.gridAutoRows = 'auto';
      box.style.gridTemplateRows = 'none';
    }
    for (const { all } of rows) {
      const top = Math.min(...all.map(e => at(e)[0])), bottom = Math.max(...all.map(e => at(e)[1])), end = after(top);
      if (bottom <= end + 1) continue;
      if (bottom - top > H) { all.forEach(spread); continue; }
      const margin = e => parseFloat(getComputedStyle(e).marginTop) || 0;
      if (boxed(box)) all.map(e => [e, margin(e) + end - top]).forEach(([e, m]) => e.style.marginTop = m + 'px');
      // Outside a box margins fall into each other: add until it has moved.
      else for (const e of all) for (let k = 0; k < 3 && at(e)[0] < end - 1; k++) e.style.marginTop = (margin(e) + end - at(e)[0]) + 'px';
    }
  };
  const table = t => {
    const head = t.tHead;
    if (!head || t.parentElement.closest('table') || t.querySelector('[rowspan]:not([rowspan="1"]), table')) return;
    const rows = Array.from(t.tBodies).flatMap(b => Array.from(b.rows));
    if (!rows.length || rows.length > 5000) return;
    const headHeight = head.getBoundingClientRect().height;
    let [top, bottom] = at(t);
    // A break between two tables, or before one, that lies directly in a box is
    // not made, so a table that crosses a page end gets a box of its own.
    if (bottom > after(top) - 2 && boxed(t.parentElement)) { const own = document.createElement('div'); t.before(own); own.appendChild(t); }
    // After the first page, what lies above may have pushed it further down than
    // is known here: a table that fits on a page is then not split at all.
    if (top >= H && bottom - top < H) t.style.breakInside = 'avoid';
    // The table starts on the next page: when not one row fits here, or when it
    // is too long for this page and where it ends is not known for certain.
    if (at(rows[0])[1] > after(top) - 2 || (top >= H && bottom > after(top) - 2 && !inBox(t))) turn(t);
    let end = after(at(t)[0]);
    const cuts = [];
    let added = 0;
    for (let i = 1; i < rows.length; i++) {
      let [a, b] = at(rows[i]);
      if (b + added > end - 2) { cuts.push(i); added += end + headHeight - (a + added); end += H; }
    }
    // The repeated heads will be real elements; only the page gaps are not.
    shift += added - cuts.length * headHeight;
    if (!cuts.length) return;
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
      part.style.breakBefore = part.style.pageBreakBefore = 'page';
      part.style.marginTop = '0';
      part.appendChild(cols.cloneNode(true));
      part.appendChild(head.cloneNode(true));
      let group = null, body = null;
      rows.slice(from, cuts[k + 1] ?? rows.length).forEach(r => {
        if (r.parentElement !== group && r.parentElement !== body) { group = r.parentElement; body = group.cloneNode(false); part.appendChild(body); }
        body.appendChild(r);
      });
      if (k === cuts.length - 1 && t.tFoot) part.appendChild(t.tFoot);
      last.style.marginBottom = '0';
      last.after(part);
      last = part;
    });
  };
  // A page break the page asks for itself ends a page here too.
  const forced = s => /^(page|always|left|right|recto|verso)$/.test(s);
  for (const e of Array.from(document.querySelectorAll('body, body *'))) {
    const last = e.previousElementSibling;
    if ((forced(getComputedStyle(e).breakBefore) || (last && forced(getComputedStyle(last).breakAfter))) && !inBox(e)) {
      const top = at(e)[0];
      shift += Math.ceil((top - 1) / H) * H - top;
    }
    if (e.tagName === 'TABLE') table(e);
    else if (boxed(e) && !inBox(e)) {
      const [top, bottom] = at(e);
      if (bottom <= after(top) + 1) continue;
      if (bottom - top <= H) { turn(e); continue; }
      if (top >= H) turn(e);
      spread(e);
    }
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
  for (const s of styles) for (const m of s.matchAll(/(?:url\(|@import\s+(?!url\())\s*['"]?([^'")\s;]+)/g)) see(m[1]);
  return found;
})()
"""#

// Waits for every picture before the page is measured, names those that show
// nothing, and fits those wider than the page.
let settle = #"""
// An SVG drawing that no XML reader takes shows as a broken picture.
if (drawing !== null) {
  const d = new DOMParser().parseFromString(drawing, 'image/svg+xml');
  const wrong = d.querySelector('parsererror');
  if (wrong) return { fault: 'not well formed (' + ((wrong.textContent.match(/error on line[^\n]*/) || ['it cannot be read'])[0]) + '); in that place write & as &amp; and < as &lt; in text, and close every tag' };
  if (d.documentElement.localName !== 'svg' || d.documentElement.namespaceURI !== 'http://www.w3.org/2000/svg') return { fault: 'its first tag has to be <svg xmlns="http://www.w3.org/2000/svg" ...>' };
}
const load = i => i.complete ? i : new Promise(r => { i.addEventListener('load', () => r(i)); i.addEventListener('error', () => r(i)); });
// A lazy picture waits to be scrolled to, which never happens here.
for (const i of document.images) i.loading = 'eager';
const pictures = await Promise.all(Array.from(document.images).filter(i => i.getAttribute('src') || i.getAttribute('srcset')).map(load));
const behind = new Set();
for (const e of document.querySelectorAll('*')) for (const m of getComputedStyle(e).backgroundImage.matchAll(/url\("([^"]+)"\)/g)) behind.add(m[1]);
for (const address of behind) { const i = new Image(); i.src = address; pictures.push(await load(i)); }
const broken = pictures.filter(i => !i.naturalWidth).map(i => i.src).filter(a => /^(sandy-doc|data):/.test(a));
if (document.documentElement.scrollWidth > innerWidth) for (const i of document.images) if (i.getBoundingClientRect().right > innerWidth) {
  i.style.setProperty('max-width', '100%', 'important');
  i.style.setProperty('height', 'auto', 'important');
}
return { broken };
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
    var notes = [String: Any]()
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
            let frame = NSRect(x: 0, y: 0, width: width, height: png ? screen : paper.height - 2 * margin)
            self.web = WKWebView(frame: frame, configuration: c)
            // 100vh is the screen of a picture, and on paper one page.
            let units = NSSelectorFromString("_setViewportSizeForCSSViewportUnits:")
            if self.web.responds(to: units) {
                typealias SetSize = @convention(c) (AnyObject, Selector, CGSize) -> Void
                let window = png ? frame.size : CGSize(width: width, height: (frame.height * shrink).rounded(.down) - 1)
                unsafeBitCast(self.web.method(for: units), to: SetSize.self)(self.web, units, window)
            }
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
                if case .success(let v) = r, let found = v as? [String] { found.forEach { refuse($0, $0.lowercased().hasPrefix("file:") ? elsewhere : offline) } }
                self.settled()
            }
        }
    }
    func settled() {
        web.callAsyncJavaScript(settle, arguments: ["drawing": svg ? decoded(source) : NSNull()], in: nil, in: .defaultClient) { r in
            guard case .success(let v) = r, let found = v as? [String: Any] else { fail("the page could not be read: \(r)") }
            if let fault = found["fault"] as? String { fail("the drawing is not valid SVG: \(fault)", 3) }
            for a in found["broken"] as? [String] ?? [] {
                let kind = (a as NSString).pathExtension.lowercased()
                refuse(a, a.hasPrefix("data:") ? "the data in it is not a picture; name a file of this job instead"
                    : kind == "svg" ? "not a drawing that shows: its <svg> tag needs xmlns=\"http://www.w3.org/2000/svg\", and & is written &amp;"
                    : "the file is damaged or not really a picture; leave it out and tell the person")
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { self.measure() }
        }
    }
    func size(_ then: @escaping (CGFloat, CGFloat) -> Void) {
        web.evaluateJavaScript("[Math.ceil(Math.max(document.documentElement.getBoundingClientRect().height, document.body ? document.body.scrollHeight : 0)), Math.ceil(document.documentElement.scrollWidth)]") { v, e in
            guard let n = v as? [NSNumber] else { fail("could not measure: \(String(describing: e))") }
            then(CGFloat(n[0].doubleValue), CGFloat(n[1].doubleValue))
        }
    }
    func measure() {
        size { height, wide in
            if png { self.picture(height); return }
            let page = ((paper.height - 2 * margin) * shrink * max(1, wide / width)).rounded(.down)
            if wide > width * 3 { fail("too wide for the paper: something is \(Int(wide)) pixels wide and a page holds \(Int(width)); give it max-width:100% or a smaller width, and let long text wrap", 3) }
            if height > page * CGFloat(maxPages) { fail("too long: more than \(maxPages) pages", 3) }
            // Everything is made smaller until the widest thing fits.
            if wide > width * 1.1 { self.notes = ["shrunk": Int(width / wide * 100), "wide": Int(wide), "holds": Int(width)] }
            self.web.evaluateJavaScript(paginate + "(\(page))", in: nil, in: .defaultClient) { r in
                if case .failure(let e) = r { fail("pages: \(e.localizedDescription)") }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { self.paged() }
            }
        }
    }
    func done(_ info: [String: Any]) -> Never {
        var i = info.merging(notes) { a, _ in a }
        i["refused"] = refused; i["watched"] = watch(web)
        // Scripts are off and WebKit drops them before anything here sees them.
        let code = decoded(source).replacingOccurrences(of: "<!--[\\s\\S]*?-->", with: "", options: .regularExpression)
        i["scripts"] = matches(#"<script\b([^>]*)>"#, code).contains { !$0[1].lowercased().contains("type=") || $0[1].lowercased().contains("javascript") || $0[1].lowercased().contains("module") }
        FileHandle.standardOutput.write(try! JSONSerialization.data(withJSONObject: i))
        exit(0)
    }
    func picture(_ content: CGFloat) {
        let most = min(maxHeight, 16_000_000 / width).rounded(.down)
        let height = min(max(content, 1), most)
        window.setContentSize(NSSize(width: width, height: height))
        web.frame = NSRect(x: 0, y: 0, width: width, height: height)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
            // What is sized by the picture itself has grown with it. It is cut
            // when something now starts below the picture.
            self.web.evaluateJavaScript("Array.from(document.querySelectorAll('body *'), e => e.getBoundingClientRect()).some(r => r.height && r.top >= \(height))", in: nil, in: .defaultClient) { r in
                let below = (try? r.get()) as? Bool ?? false
                self.size { now, wide in
                    if wide > width { self.notes["wider"] = Int(wide) }
                    if content > most { self.notes["tall"] = Int(most) }
                    else if now > height + 1, below { self.notes["grown"] = true }
                    self.snapshot(height)
                }
            }
        }
    }
    func snapshot(_ height: CGFloat) {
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
            self.done(["width": Int(width), "height": Int(height), "blank": blank])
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
