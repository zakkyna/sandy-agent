// What Sandy makes PDF files and pictures with: WebKit lays out an HTML page or
// an SVG drawing. For a PDF the helper itself decides where each page ends, and
// draws the laid-out page strip by strip onto the sheets. It runs inside its
// own confinement (crates/host/src/tools/maker.sb).
// usage: sandy-maker <job folder> <page .html|.svg> <output .pdf|.png> <A4|Letter> <portrait|landscape> <png width>
// The page is read from where it lies, but every address in it is a path of the
// job folder. A page from outside gets none: its job folder is "-". On success one
// line of JSON goes to the standard output.
import AppKit
import WebKit
import PDFKit
import AVFoundation
import CoreVideo

func fail(_ m: String, _ code: Int32 = 1) -> Never { FileHandle.standardError.write((m + "\n").data(using: .utf8)!); exit(code) }

typealias SetDaemon = @convention(c) (UInt8) -> Int32
if let f = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "SetApplicationIsDaemon") {
    _ = unsafeBitCast(f, to: SetDaemon.self)(1)
}

let a = CommandLine.arguments
if a.count == 6 && a[1] == "film" { makeFilm(pdf: a[2], sound: a[3], output: a[4], seconds: Double(a[5]) ?? 0); exit(0) }
if a.count != 7 { fail("usage: sandy-maker <job> <input> <output> <A4|Letter> <portrait|landscape> <width>", 2) }
func real(_ p: String) -> String? { guard let r = realpath(p, nil) else { return nil }; defer { free(r) }; return String(cString: r) }
func jobFolder() -> String { guard let r = real(a[1]) else { fail("no job folder", 2) }; return r }
let alone = a[1] == "-"
let job = alone ? "" : jobFolder()
guard let input = real(a[2]) else { fail("no page", 2) }
let out = URL(fileURLWithPath: a[3])
let png = out.pathExtension.lowercased() == "png"
// The sheet of a PDF and its margins, in points. A page may ask for its own.
let papers: [(String, CGFloat, CGFloat)] = [("A4", 595, 842), ("Letter", 612, 792), ("A3", 842, 1191), ("A5", 420, 595), ("Legal", 612, 1008)]
var paper = a[4] == "Film" ? NSSize(width: 1440, height: 810) : a[4] == "Letter" ? NSSize(width: 612, height: 792) : NSSize(width: 595, height: 842)
if a[5] == "landscape" { paper = NSSize(width: paper.height, height: paper.width) }
var margins = a[4] == "Film" ? NSEdgeInsetsZero : NSEdgeInsets(top: 40, left: 40, bottom: 40, right: 40)
func room() -> NSSize { NSSize(width: paper.width - margins.left - margins.right, height: paper.height - margins.top - margins.bottom) }
// One CSS pixel on paper, in points, as browsers print it; less when something
// too wide makes the whole page smaller.
var pixel: CGFloat = 0.75
// How much of that WebKit does. macOS shows letters filled with a background only
// when they need not be made smaller afterwards, but then lines are whole points.
var zoomed = false
var zoom: CGFloat { zoomed ? pixel : 1 }
let smallest: CGFloat = 0.6
var width = CGFloat(min(max(Int(a[6]) ?? 1200, 100), 3000))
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
var refused = [[String]]()
var named = Set<String>()
func refuse(_ address: String, _ why: String) {
    let short = address.replacingOccurrences(of: "sandy-doc://job/", with: "").replacingOccurrences(of: "sandy-doc:", with: "")
    let a = String(short.prefix(200))
    if refused.count < 20, named.insert(a).inserted { refused.append([a, why]) }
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

// A page and a drawing are taken as they look once nothing in them moves any more: a
// colour that fades would else still show what was there before, and what an
// animation brings in would be missing. One without an end does not count, and one that
// follows scrolling runs by itself, as a sheet is never scrolled.
let still = ["", "::before", "::after"].map { "*:not(#sandy#sandy)" + $0 }.joined(separator: ", ") + " { transition: none !important; animation-duration: 0s !important; animation-delay: 0s !important; animation-timeline: auto !important }"

// Without a doctype WebKit lays a page out as browsers did long ago: the page is
// then always as tall as the window, and tables take their own size of text.
func standard(_ page: Data) -> Data {
    if page.starts(with: [0xff, 0xfe]) || page.starts(with: [0xfe, 0xff]) { return page }
    if !matches(#"\A\x{FEFF}?(?>\s+|<!--[\s\S]*?-->)*+<!doctype"#, String(decoding: page.prefix(20_000), as: UTF8.self)).isEmpty { return page }
    return Data("<!doctype html>".utf8) + (page.starts(with: [0xef, 0xbb, 0xbf]) ? page.dropFirst(3) : page)
}

final class Files: NSObject, WKURLSchemeHandler {
    var total = 0, count = 0
    // What the style sheets of the job say.
    var styles = ""
    // The files of the job that went into the page, by their path.
    var loaded = [String]()
    // The drawings with a gradient that something may be seen through, by address.
    var fading = [String: String]()
    // A file of the job, or why it is not given.
    func load(_ url: URL) -> (Data?, String, String) {
        guard url.host == "job" else { return (nil, "", elsewhere) }
        if alone { return (nil, "", "a page from outside loads no other file of this job; when the person wants it in, write a page of your own that names it") }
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
        let name = String(file.dropFirst(job.count + 1))
        if !loaded.contains(name) { loaded.append(name) }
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
        if type == "image/svg+xml", let end = body?.range(of: Data("</svg>".utf8), options: .backwards) {
            body?.insert(contentsOf: Data("<style>\(still)</style>".utf8), at: end.lowerBound)
        }
        guard let data = body else {
            refuse(url.absoluteString, why)
            task.didFailWithError(URLError(.fileDoesNotExist)); return
        }
        if type == "text/css" { styles += decoded(data) }
        if type == "text/css" || type == "image/svg+xml" { unloadable(decoded(data), drawing: type == "image/svg+xml") }
        if type == "image/svg+xml", !matches(#"stop-opacity|stop-color\s*[:=]\s*["']?\s*(transparent|rgba|hsla)"#, decoded(data)).isEmpty { fading[url.absoluteString] = decoded(data) }
        var h = ["Content-Type": type, "Content-Length": String(data.count), "Content-Security-Policy": csp, "X-DNS-Prefetch-Control": "off"]
        if type.hasPrefix("text/") { h["Content-Type"] = type + "; charset=utf-8" }
        task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: h)!)
        task.didReceive(data)
        task.didFinish()
    }
    func webView(_ w: WKWebView, stop task: WKURLSchemeTask) {}
}

// The next four scripts are for PDFs. Like all here they are the helper's own and
// run in a world of their own; the page's scripts are off.
//
// The paper the page asks for with @page, in points, and what holds for all.
let sheet = #"""
(() => {
  const rule = document.createElement('style');
  // The paper's margins stand in place of the browser's own margin of the body.
  rule.textContent = ':where(body) { margin: 0 } *, *::before, *::after { -webkit-print-color-adjust: exact !important; print-color-adjust: exact !important } ::-webkit-scrollbar { display: none }';
  (document.head || document.documentElement).prepend(rule);
  // An element no rule of the page is meant for measures the lengths.
  const asked = {}, probe = document.documentElement.appendChild(document.createElement('sandy-measure'));
  probe.style.cssText = 'all: initial; display: block';
  const points = length => { probe.style.width = ''; probe.style.width = length; return probe.style.width ? parseFloat(getComputedStyle(probe).width) * 0.75 : null; };
  const read = rules => {
    for (const r of rules) {
      if (r instanceof CSSPageRule) {
        if (r.selectorText) continue;
        for (const side of ['top', 'right', 'bottom', 'left']) { const n = points(r.style.getPropertyValue('margin-' + side)); if (n !== null) asked[side] = n; }
        const size = r.style.getPropertyValue('size').toLowerCase().split(' ').filter(Boolean);
        const turned = size.find(w => /^(landscape|portrait)$/.test(w)), rest = size.filter(w => w !== turned && w !== 'auto');
        if (turned) asked.turned = turned;
        if (rest.length) { const [w, h = w] = rest.map(points); if (w && h) { asked.width = w; asked.height = h; } else asked.name = rest[0]; }
      } else if (!r.media || matchMedia(r.media.mediaText).matches) read((r.styleSheet || r).cssRules || []);
    }
  };
  // A sheet from a data: address does not let itself be read.
  for (const s of document.styleSheets) if (matchMedia(s.media.mediaText).matches) try { read(s.cssRules); } catch {}
  probe.remove();
  asked.letters = Array.from(document.querySelectorAll('*')).some(e => getComputedStyle(e).webkitBackgroundClip.includes('text'));
  return asked;
})()
"""#

// How wide the page is once nothing in it is left to scroll: paper cannot.
let unrolled = """
(() => {
  for (const e of document.querySelectorAll('body *')) {
    if (e.scrollWidth <= e.clientWidth + 1 && e.scrollHeight <= e.clientHeight + 1) continue;
    const s = getComputedStyle(e);
    if (/auto|scroll/.test(s.overflowX + s.overflowY) && s.display !== 'inline') for (const [name, value] of [['overflow', 'visible'], ['height', 'auto'], ['max-height', 'none']]) e.style.setProperty(name, value, 'important');
  }
  return Math.max(document.documentElement.scrollWidth, document.body ? document.body.scrollWidth : 0);
})()
"""

// What a PDF cannot draw is replaced before it is drawn: a gradient that
// something is seen through comes out solid, a conic one not at all, and a mask
// as a black box. Drawn as a picture each gradient is right.
let mend = #"""
const notes = {};
// Pictures taller than a page are made to fit it.
for (const e of document.querySelectorAll('img, svg')) {
  const r = e.getBoundingClientRect();
  if (r.height <= room || e.ownerSVGElement) continue;
  if (e.viewBox && !e.getAttribute('viewBox')) e.setAttribute('viewBox', `0 0 ${r.width} ${r.height}`);
  for (const [name, value] of [['min-width', '0'], ['min-height', '0'], ['max-height', 'none'], ['height', room + 'px'], ['width', r.width * room / r.height + 'px']]) e.style.setProperty(name, value, 'important');
}
const drawn = new Map();
const picture = async (css, w, h) => {
  const key = [css, w, h].join();
  if (!drawn.has(key)) {
    // Three times its size, but no more than 4 million dots.
    const k = Math.min(3, Math.sqrt(4e6 / (w * h))), i = new Image(), c = document.createElement('canvas');
    c.width = Math.max(1, Math.round(w * k)); c.height = Math.max(1, Math.round(h * k));
    i.src = 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${c.width}" height="${c.height}" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none"><foreignObject width="${w}" height="${h}"><div xmlns="http://www.w3.org/1999/xhtml" style="height:${h}px;background:${css}"></div></foreignObject></svg>`);
    // An older macOS may not give the picture out: the gradient is then left out.
    try { await i.decode(); c.getContext('2d').drawImage(i, 0, 0, c.width, c.height); drawn.set(key, `url(${c.toDataURL()})`); } catch { notes.gradients = true; drawn.set(key, 'none'); }
  }
  return drawn.get(key);
};
const undrawable = css => /conic-gradient|gradient\(.*(rgba\(|hsla\(| \/ )/.test(css);
const extra = document.head.appendChild(document.createElement('style'));
let marked = 0;
const all = Array.from(document.querySelectorAll('*'));
for (const e of all) for (const part of ['', '::before', '::after']) {
  const s = getComputedStyle(e, part || null), set = {};
  if (part && /^(none|normal)$/.test(s.content)) continue;
  if (part && s.position === 'fixed') {
    // It becomes an element that looks the same, so that all that is fixed goes
    // one way. Beside the body no rule such as :first-child counts it.
    const own = document.createElement('sandy-fixed'), mark = e.dataset.sandyMark = e.dataset.sandyMark || ++marked;
    for (const name of s) if (name !== 'content') own.style.setProperty(name, s.getPropertyValue(name), /^(visibility|pointer-events)$/.test(name) ? '' : 'important');
    own.dataset.sandyMark = ++marked;
    extra.textContent += `[data-sandy-mark="${marked}"]::before{all:unset;content:${s.content}}[data-sandy-mark="${mark}"]${part}{content:none !important}`;
    document.body[part.slice(2)](own);
    all.push(own);
    continue;
  }
  if (/url|gradient/.test(s.webkitMaskImage) && !e.closest('svg')) { notes.masks = true; set['-webkit-mask-image'] = 'none'; }
  const bad = undrawable(s.backgroundImage), border = undrawable(s.borderImageSource);
  if (bad || border) {
    // The background of the body is that of the whole page.
    const box = e === document.body && getComputedStyle(document.documentElement).backgroundImage === 'none' ? document.documentElement : e;
    const lines = Array.from(box.getClientRects()), of = name => parseFloat(s[name]) || 0;
    let w = box.clientWidth || lines.reduce((sum, r) => sum + r.width, 0), h = box.clientHeight || (lines[0] || {}).height || 0;
    if (part) { const inner = s.boxSizing !== 'border-box'; w = of('width') + (inner ? of('paddingLeft') + of('paddingRight') : 0); h = of('height') + (inner ? of('paddingTop') + of('paddingBottom') : 0); }
    if (bad && w && h) {
      const sizes = s.backgroundSize.split(', '), layers = [];
      for (const [i, layer] of s.backgroundImage.split(/, (?=(?:[a-z-]*gradient|url|image-set)\(|none)/).entries()) {
        const size = sizes[i % sizes.length];
        if (!undrawable(layer)) { layers.push([layer, size]); continue; }
        const [x, y = 'auto'] = size.split(' ').map(v => /^[\d.]/.test(v) ? v : '100%');
        const span = (v, all) => Math.max(1, v.endsWith('%') ? all * parseFloat(v) / 100 : parseFloat(v)), tall = y === 'auto' ? '100%' : y;
        layers.push([await picture(layer, span(x, w), span(tall, h)), x + ' ' + tall]);
      }
      set['background-image'] = layers.map(l => l[0]).join(', ');
      set['background-size'] = layers.map(l => l[1]).join(', ');
    }
    if (border && w && h) {
      // The slices of a gradient are counted in its own pixels, those of a picture in dots.
      const [W, H] = [w + of('borderLeftWidth') + of('borderRightWidth'), h + of('borderTopWidth') + of('borderBottomWidth')];
      set['border-image-source'] = await picture(s.borderImageSource, W, H);
      const k = Math.min(3, Math.sqrt(4e6 / (W * H)));
      set['border-image-slice'] = s.borderImageSlice.replace(/[\d.]+(?![\d.%])/g, n => n * k);
    }
  }
  if (!Object.keys(set).length) continue;
  if (part) { e.dataset.sandyMark = e.dataset.sandyMark || ++marked; extra.textContent += `[data-sandy-mark="${e.dataset.sandyMark}"]${part}{${Object.entries(set).map(([k, v]) => `${k}:${v} !important`).join(';')}}`; }
  else for (const [k, v] of Object.entries(set)) e.style.setProperty(k, v, 'important');
}
// In a drawing the gradient fills a pattern instead, which is drawn as it looks.
const patterned = (root, all) => {
  for (const g of Array.from(root.querySelectorAll('linearGradient, radialGradient'))) {
    if (!g.id || !(all || Array.from(g.querySelectorAll('stop'), e => getComputedStyle(e)).some(s => s.stopOpacity < 1 || /rgba|\//.test(s.stopColor)))) continue;
    const make = name => root.createElementNS('http://www.w3.org/2000/svg', name), pattern = make('pattern'), rect = make('rect');
    const own = g.getAttribute('gradientUnits') === 'userSpaceOnUse', svg = g.ownerSVGElement;
    const [x, y, w, h] = own ? (svg.getAttribute('viewBox') || `0 0 ${parseFloat(svg.getAttribute('width')) || 300} ${parseFloat(svg.getAttribute('height')) || 150}`).trim().split(/[\s,]+/) : [0, 0, 1, 1];
    for (const e of [pattern, rect]) for (const [name, value] of Object.entries({ x, y, width: w, height: h })) e.setAttribute(name, value);
    pattern.setAttribute(own ? 'patternUnits' : 'patternContentUnits', own ? 'userSpaceOnUse' : 'objectBoundingBox');
    pattern.id = g.id;
    pattern.dataset.sandy = '';
    g.id += '-sandy';
    rect.setAttribute('fill', `url(#${g.id})`);
    pattern.appendChild(rect);
    g.after(pattern);
  }
  return root;
};
patterned(document, false);
// WebKit goes on painting the gradient it knew until the drawing is put in anew.
if (document.querySelector('pattern[data-sandy]')) for (const e of document.querySelectorAll('svg')) if (!e.ownerSVGElement) { const drawn = e.cloneNode(true); e.replaceWith(drawn); drawn.setCurrentTime(86400); }
for (const i of document.images) if (fading[i.currentSrc]) {
  const d = patterned(new DOMParser().parseFromString(fading[i.currentSrc], 'image/svg+xml'), true);
  i.removeAttribute('srcset');
  i.src = 'data:image/svg+xml,' + encodeURIComponent(new XMLSerializer().serializeToString(d));
  await i.decode().catch(() => {});
}
return notes;
"""#

// Chooses where the pages end; nothing in the page is changed. `room` is the
// height of a page in CSS pixels, `margin` that of the margin above it, `edge` the
// usual margin, 40 points, and `dot` the thinnest line WebKit paints. Gives for
// each sheet its strips, as [x, y, width, height, and where that comes to lie on
// the sheet: x, y], and its links.
let paginate = #"""
((room, margin, edge, dot) => {
  // What must not be cut, as [top, bottom], by what gives way first: what asks to
  // stay together, the edges of a box with what is next to them, what belongs to
  // the next line, table rows, lines and pictures.
  const [kept, edged, tied, rows, solid] = [[], [], [], [], []];
  // The lines of text once more, with their room and where their ink begins and ends.
  const lines = [], pictures = [], pen = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  // Where a part begins that is a sheet of its own: as tall as one, with all it holds.
  const sheets = [], starts = [], boxes = [], forced = [], heads = [], links = [], notes = {};
  const root = document.documentElement, body = document.body || root, bare = 'rgba(0, 0, 0, 0)';
  const place = r => [r.top + scrollY, r.bottom + scrollY];
  const paint = getComputedStyle(root).backgroundColor !== bare ? getComputedStyle(root).backgroundColor : getComputedStyle(body).backgroundColor;
  const breaks = s => /^(page|always|left|right|recto|verso)$/.test(s), avoids = s => /^avoid/.test(s);
  let titles = [], head = 0, foot = 0;
  // The highest and the lowest of what was seen inside an element.
  const add = (seen, strip) => { if (!seen.first || strip[0] < seen.first[0]) seen.first = strip; if (!seen.last || strip[1] > seen.last[1]) seen.last = strip; };
  const see = (seen, [top, bottom], clip, r, picture) => {
    const strip = [Math.max(top, clip[0]), Math.min(bottom, clip[1]), r.left, r.right, picture];
    if (strip[1] <= strip[0]) return;
    solid.push(strip); starts.push(strip); add(seen, strip);
    // A heading goes with the first line below it.
    titles = titles.filter(t => { if (strip[0] < t[1] - 1) return true; tied.push([t[0], strip[1]]); return false; });
  };
  const pseudo = e => ['::before', '::after'].some(part => !/^(none|normal)$/.test(getComputedStyle(e, part).content));
  // Rows that share a line: how much of it lies below the end of the upper one.
  const under = row => row && row.cells && row.cells[0] && getComputedStyle(row).borderCollapse === 'collapse' ? Math.ceil(parseFloat(getComputedStyle(row.cells[0]).borderBottomWidth) / 2) : 0;
  const visit = (e, clip) => {
    const s = getComputedStyle(e), seen = {};
    if (s.display === 'none' || s.opacity === '0') return seen;
    const r = e.getBoundingClientRect(), at = place(r), shown = s.visibility === 'visible';
    if (breaks(s.breakBefore)) forced.push(at[0]);
    if (breaks(s.breakAfter)) forced.push(at[1]);
    if (r.height) starts.push(at);
    // What is fixed to the page is drawn on every sheet, as browsers print it.
    if (s.position === 'fixed') {
      e.dataset.sandyFixed = '';
      return seen;
    }
    if (/^(img|svg|canvas|input|textarea|select|progress|meter|video|iframe|object|embed)$/i.test(e.tagName)) {
      if (shown && r.width) { see(seen, at, clip, r, true); pictures.push({ from: at[0], to: at[1] }); }
      return seen;
    }
    if (e.href && e.getAttribute('href')) for (const l of e.getClientRects()) links.push([e.getAttribute('href').trim(), l.left, ...place(l), l.width]);
    const inside = s.overflowY === 'visible' || e === body || e === root ? clip : [Math.max(clip[0], at[0]), Math.min(clip[1], at[1])];
    const lineHeight = parseFloat(s.lineHeight) || Infinity;
    for (const child of e.childNodes) {
      if (child.nodeType === 1) { const c = visit(child, inside); if (c.first) { add(seen, c.first); add(seen, c.last); } }
      else if (child.nodeType === 3 && shown && child.data.trim()) {
        const range = document.createRange();
        range.selectNodeContents(child);
        for (const l of range.getClientRects()) {
          // Where lines are set closer than their letters may be tall, they overlap.
          const [top, bottom] = place(l), spare = Math.max(0, bottom - top - lineHeight) / 2;
          if (!l.width) continue;
          see(seen, [top + spare, bottom - spare], inside, l);
          let high = 1, low = 1;
          if (spare) {
            pen.font = s.font;
            const m = pen.measureText(child.data), k = (bottom - top) / (m.fontBoundingBoxAscent + m.fontBoundingBoxDescent);
            high = (m.fontBoundingBoxAscent - m.actualBoundingBoxAscent) * k; low = (m.fontBoundingBoxDescent - m.actualBoundingBoxDescent) * k;
          }
          lines.push({ from: top + spare, to: bottom - spare, top, bottom, high: top + high, low: bottom - low, x: l.left + l.width / 2, of: e });
        }
      }
    }
    const page = e === root || e === body;
    const box = shown && r.width && r.height && (s.boxShadow !== 'none' || ['Top', 'Right', 'Bottom', 'Left'].some(side => parseFloat(s['border' + side + 'Width'])) || (!page && (s.backgroundImage !== 'none' || ![bare, paint].includes(s.backgroundColor) || pseudo(e))));
    if (box) {
      // Something one can see: an edge stays with what is next to it inside,
      // across its padding and a margin. More empty room than that, as in the
      // shorter of two columns, is where a page may well end.
      const near = side => (parseFloat(s['padding' + side]) || 0) + (parseFloat(s['border' + side + 'Width']) || 0) + edge;
      const [top, bottom] = [Math.max(at[0], clip[0]), Math.min(at[1], clip[1])];
      // Where what is in it begins and ends.
      let [opens, closes] = [top, bottom];
      if (!seen.first) see(seen, at, clip, r);
      else {
        if (seen.first[0] - at[0] <= near('Top')) { edged.push([at[0], seen.first[1]]); opens = seen.first[0]; }
        if (at[1] - seen.last[1] <= near('Bottom')) { edged.push([seen.last[0], at[1]]); closes = seen.last[1]; }
      }
      // The cells of a table share their lines, and rows end where they end.
      if (/^table/.test(s.display)) [opens, closes] = [top, bottom];
      boxes.push([top, bottom, seen.last ? seen.last[1] : at[1], e, opens, closes]);
    }
    if (Math.abs(r.height - room) < 2 && !(seen.last && seen.last[1] > at[1] + 1)) sheets.push(at[0]);
    if (/^H[1-6]$/.test(e.tagName) || avoids(s.breakAfter)) titles.push(at);
    // So is a card or a table when it is small: nobody would tear it.
    if (avoids(s.breakInside) || e.tagName === 'FIGURE' || ((box || e.tagName === 'TABLE') && r.height <= room / 3)) kept.push(at);
    if (s.columnCount > 1 || e.clientWidth >= 2 * parseFloat(s.columnWidth)) { kept.push(at); if (r.height > room) notes.columns = true; }
    if (s.display === 'table-row') rows.push([...at, under(e)]);
    if (e.tagName === 'TABLE' && e.tHead && getComputedStyle(e.tHead).display === 'table-header-group') {
      const inner = Array.from(e.tBodies).flatMap(b => Array.from(b.rows)).map(row => place(row.getBoundingClientRect())), head = place(e.tHead.getBoundingClientRect());
      if (inner.length) {
        tied.push([at[0], inner[0][1]]);
        heads.push({ x: r.left, width: r.width, top: head[0], height: head[1] - head[0], line: under(e.tHead.rows[e.tHead.rows.length - 1]), from: inner[0][0], to: inner[inner.length - 1][1] });
      }
    }
    return seen;
  };
  visit(root, [0, Infinity]);
  // counter(page) counts only in what is fixed, unless the page keeps a counter of
  // that name itself.
  const counted = { fixed: false, loose: false, own: false };
  for (const e of [root, ...root.querySelectorAll('*')]) for (const part of ['', '::before', '::after']) {
    const s = getComputedStyle(e, part || null);
    if (/\bpages?\b/.test(s.counterReset + ' ' + s.counterIncrement)) counted.own = true;
    if (!part || /^(none|normal)$/.test(s.content) || s.display === 'none') continue;
    if (/counters?\(\s*pages?\b/.test(s.content)) counted[e.closest('[data-sandy-fixed]') ? 'fixed' : 'loose'] = true;
  }
  if (counted.loose && !counted.own) notes.numbers = true;
  // What is fixed at the top or the foot keeps that room free on the sheets a
  // text goes on to. Of what is taller, as a frame, only its lines and what lies
  // in it do; what stands beside the text needs none.
  const px = parseFloat, keep = (top, bottom) => (bottom <= room / 3 && (head = Math.max(head, bottom))) || (top >= room / 1.5 && (foot = Math.max(foot, room - top)));
  const guard = e => {
    const r = e.getBoundingClientRect(), at = place(r), s = getComputedStyle(e);
    if (!r.width || !r.height || !solid.some(([, , left, right]) => left < r.right && right > r.left) || keep(...at) || r.height < room / 2) return;
    for (const part of [null, '::before', '::after']) for (const side of ['Top', 'Bottom']) {
      const p = getComputedStyle(e, part), width = `border${side}Width`;
      const line = Math.max(px(p[width]), p.outlineStyle === 'none' ? 0 : -px(p.outlineOffset), p.stroke === 'none' ? 0 : px(p.strokeWidth), ...Array.from(p.boxShadow.matchAll(/([\d.]+)px inset/g), m => +m[1]));
      const deep = line + (part ? px(s[width]) + px(p[side.toLowerCase()]) : 0);
      if (line > 0 && deep > 0) side === 'Top' ? keep(at[0], at[0] + deep) : keep(at[1] - deep, at[1]);
    }
    Array.from(e.children, guard);
  };
  root.querySelectorAll('[data-sandy-fixed]').forEach(guard);
  // What is fixed lies below the content on each sheet when it does so on the
  // screen: a line of text is then found in front of it.
  const touch = document.head.appendChild(document.createElement('style'));
  touch.textContent = '* { pointer-events: auto !important }';
  for (const e of root.querySelectorAll('[data-sandy-fixed]')) {
    let below = parseFloat(getComputedStyle(e).zIndex) < 0;
    for (const l of lines) {
      // Lines below the room kept for a footer come to another sheet.
      if (below || l.to > innerHeight - foot) continue;
      const hit = document.elementsFromPoint(l.x, (l.from + l.to) / 2), text = hit.indexOf(l.of), at = hit.findIndex(h => e.contains(h));
      if (text < 0 || at < 0) continue;
      if (text < at) below = true;
    }
    e.dataset.sandyFixed = below ? 'under' : 'over';
  }
  touch.remove();
  const layers = ['under', 'over'].filter(w => root.querySelector(`[data-sandy-fixed=${w}]`));
  const within = (strips, y) => strips.find(([top, bottom]) => top < y - 0.5 && y < bottom - 0.5);
  const shown = solid.concat(boxes), left = y => shown.some(([, bottom]) => bottom > y + 1);
  const holding = (from, to) => shown.some(([top, bottom]) => bottom > from + 1 && top < to - 1);
  // The lowest place up to `limit` that cuts nothing, or null.
  const lowest = (from, limit) => {
    // A rule that leaves the page less than 60% full gives way to a weaker one
    // that fills it much better: rows or cards side by side may never end at one
    // height. But where only what the end of the page itself would cut moves to
    // the next one, as a large card, a third is enough.
    const all = limit - from;
    let best = null;
    for (const strips of [kept, edged, tied, rows, solid].map((_, i, rules) => rules.slice(i).flat())) {
      const fitting = strips.filter(([top, bottom, , , picture]) => (picture || bottom - top <= all) && bottom > from && top < limit);
      const moved = fitting.reduce((least, [top, bottom]) => bottom > limit + 0.5 ? Math.min(least, top) : least, limit);
      let y = limit;
      for (let cut; (cut = within(fitting, y));) y = cut[0];
      if (holding(from, y) && (best === null || y > best + all / 5)) best = y;
      if (y > from + all * 0.6 || (y > from + all / 3 && y > moved - edge * 2)) break;
    }
    return best;
  };
  // Where the next page starts: at the first thing that is not over yet, so the
  // empty space between two blocks is left out.
  const next = y => {
    let from = Infinity;
    for (const [top, bottom] of starts) if (bottom > y + 0.5 && top >= y - 1.5) from = Math.min(from, top);
    if (within(solid, y) || boxes.some(([top, bottom, last]) => top < y - 1.5 && bottom > y + 1 && last <= y + 0.5)) from = Math.min(from, y);
    return from;
  };
  forced.sort((a, b) => a - b);
  // A page without a margin of its own keeps the usual room above and below what
  // would else be where a printer cuts: text and pictures nearer the paper's edge
  // than a third of that margin. A box drawn over the end of a page keeps its
  // colour to the edge, and gets no room.
  const ink = lines.concat(pictures);
  const first = ink.reduce((least, l) => Math.min(least, l.from), Infinity), end = solid.reduce((most, strip) => Math.max(most, strip[1]), 0);
  const rim = Math.max(0, Math.min(edge, first) - margin), torn = y => boxes.some(([top, bottom]) => top < y - 1 && bottom > y + 1);
  // Text keeps the distance from what is fixed that it has on the first sheet.
  const taken = foot, apart = head ? Math.max(edge / 5, Math.min(first - head, edge / 2)) : edge / 5;
  // A part with this much room of its own above it has that distance by itself.
  const spared = first < head ? head + apart : Math.min(first, head + apart);
  if (foot) foot += apart;
  if (head) head += apart;
  // A box with a line around it, whose empty end passes `goal`, still gets its lower
  // line: where to leave out some of that room, and where the box goes on and ends.
  // A picture behind it would show the gap.
  const shorter = goal => {
    const open = boxes.filter(([, bottom]) => bottom > goal), ends = open.map(box => box[1]), looks = open.map(box => getComputedStyle(box[3]));
    if (!looks.some(s => px(s.borderBottomWidth)) || looks.concat(getComputedStyle(root), getComputedStyle(body)).some(s => s.backgroundImage !== 'none')) return;
    const on = Math.min(...ends) - Math.max(...looks.map(s => Math.max(px(s.borderBottomWidth), px(s.borderBottomLeftRadius)))), off = on - (Math.max(...ends) - goal);
    if (!shown.some(([, bottom]) => bottom <= goal && bottom > off)) return [off, on, Math.max(...ends)];
  };
  // What stands just above a box is its title, unless it is nearer to what is above
  // it, or is a box itself and not much lower, as the rows of a list are. Where a page
  // would end between the two, it ends above the title.
  const titled = (from, at) => {
    const below = boxes.filter(([top, bottom]) => Math.abs(top - at) < 1.5 && bottom > at + 1.5).map(([top, bottom]) => bottom - top);
    const above = shown.filter(([, bottom]) => bottom > from + 1 && bottom <= at + 1), near = Math.max(...above.map(strip => strip[1]));
    const top = Math.min(...above.filter(strip => strip[1] > near - 1).map(strip => strip[0])), before = Math.max(from, ...above.map(strip => strip[1]).filter(bottom => bottom <= top + 1));
    // With nothing above it on its page, it would go to the next page for ever.
    if (!below.length || !above.length || before === from || at - top > edge || top - before < at - near - 1) return at;
    if (boxes.some(([, bottom]) => Math.abs(bottom - near) < 1) && Math.max(...below) < (at - top) * 4) return at;
    return Math.abs(lowest(from, top) - top) < 1.5 && holding(from, top) ? top : at;
  };
  // Half of a table's outer lines lies outside the table, so in the margin.
  const spill = 3;
  const pages = [];
  for (let y = 0, on = false; y < Infinity && pages.length <= 200;) {
    // The heads of the tables that go on here are drawn again.
    let again = heads.filter(h => h.from < y + 1 && y < h.to - 1 && h.height <= room / 4);
    again = again.filter(h => !again.some(o => o !== h && o.top < h.top && o.x <= h.x && o.x + o.width >= h.x + h.width));
    const mine = ink.filter(l => l.from >= y - 0.5), high = l => margin + head + l.from - y < edge / 3;
    // A part that has that room itself, as a cover or a sheet of its own, gets
    // none, nor does a picture that needs it.
    const own = sheets.some(top => Math.abs(top - y) < 1.5) && !lines.some(l => l.from > y && l.from < y + room && l.to > y + room - taken);
    const tall = pictures.find(p => Math.abs(p.from - y) < 1.5 && p.to - y > room - head - foot), low = own ? 0 : foot;
    const near = ([top, bottom]) => bottom > y + 1 && top < y + spared - 1;
    const free = own || tall || !(solid.some(near) || boxes.some(box => near(box) && box[1] - box[0] < room * 0.9));
    const above = pages.length ? Math.max(free ? 0 : head, on && (again.length || mine.some(high)) ? rim : 0) : 0;
    let top = above + Math.max(0, ...again.map(h => h.height));
    // One pixel is allowed for: 297mm is a little more than A4 in whole points.
    let limit = y + room - top + 1;
    const asked = forced.find(f => f > y + 1 && f <= limit && !within(solid, f) && !within(rows, f) && left(f));
    if (asked && !holding(y, asked)) { y = next(asked); on = false; continue; }
    let last = !asked && !left(limit) && !(low && end > limit - taken), to = asked || limit, line, shut;
    if (!asked && !last) {
      to = lowest(y, limit - low);
      if (rim > low && to !== null && !torn(to) && mine.some(l => l.to <= to + 0.5 && margin + room - top - (l.to - y) < edge / 3)) {
        const higher = lowest(y, limit - rim);
        if (higher !== null && !torn(higher)) to = higher;
      }
      if (to === null) {
        // Everything here is cut, but a picture that fits the sheet rather goes
        // under what is fixed at its foot.
        again = []; top = above; limit = y + room - top + 1;
        const through = pictures.find(p => p.from < limit - low && p.to > limit - low && p.to <= limit);
        to = lowest(y, limit - low) ?? (through ? through.to : limit - low);
      }
      const rest = () => !solid.some(([, bottom]) => bottom > to + 1) && !boxes.some(([, bottom, , e]) => bottom > to + 1 && pseudo(e));
      if (rest()) {
        // Only the empty ends of boxes are left. A box of which neither two thirds nor
        // half a sheet would show begins the next one: its room may be there to write in.
        const least = ([top, bottom]) => Math.min((bottom - top) * 2 / 3, (limit - low - y) / 2);
        const tops = boxes.filter(box => limit - low - box[0] < least(box)).map(([top]) => top);
        to = (tops.length ? lowest(y, Math.min(...tops)) : null) ?? to;
      }
      to = titled(y, to);
      if (ink.some(l => l.from < to - 1 && l.to > to + 1)) notes.cut = true;
      if (kept.some(([top, bottom]) => bottom - top <= room && top < to - 1 && bottom > to + 1)) notes.torn = true;
      line = rows.find(row => row[2] && Math.abs(row[1] - to) < 1);
      if (line) to += Math.max(line[2], dot);
      // The empty end of a box needs no sheet of its own.
      if (rest()) { last = notes.rest = true; to = limit; shut = shorter(limit - foot); }
    }
    const strips = again.map(h => {
      // With what lies behind it, unless something else stands beside it.
      const wide = !solid.some(([a, b, left, right]) => b > h.top + 1 && a < h.top + h.height - 1 && (left < h.x - 1 || right > h.x + h.width + 1));
      return [wide ? -spill : h.x, h.top, wide ? innerWidth + 2 * spill : h.width, h.height + h.line, wide ? -spill : h.x, top - h.height];
    });
    // WebKit also draws what only touches the strip: a line would be in its text,
    // though not seen, and a picture can show as a hair.
    let [a, b] = [y, last || line || shown.some(strip => strip[1] > to - dot && strip[1] <= to + 0.5) ? to : to - dot];
    for (const l of lines) {
      if (l.to <= y + 0.5 && l.bottom > a - dot) a = Math.ceil(l.bottom / dot) * dot;
      if (l.from >= to - 0.5 && l.top < b + dot) b = Math.floor(l.top / dot) * dot;
    }
    for (const l of lines) {
      if (l.from >= y - 0.5 && l.high < a && l.from < a + 9) a = Math.floor(l.high / dot) * dot;
      if (l.to <= to + 0.5 && l.low > b && l.to > b - 9) b = Math.ceil(l.low / dot) * dot;
    }
    if (shut) { strips.push([-spill, shut[1], innerWidth + 2 * spill, shut[2] - shut[1], -spill, top + shut[0] - y]); b = shut[0] + 1; }
    strips.push([-spill, a, innerWidth + 2 * spill, b - a, -spill, top + a - y]);
    // A box of which only an edge or its padding would show, before the end or
    // after it, is not painted on that sheet. WebKit draws a hair even of one that
    // begins just at the end.
    const off = (e, page) => { e.dataset.sandyOff = `${e.dataset.sandyOff || ''} ${page}`; };
    for (const box of boxes) {
      const [start, bottom, , e, opens, closes] = box;
      if (start < to + 0.5 && opens > to - 0.5) off(e, pages.length);
      else if (start < to && closes < to + 0.5 && bottom > to + 0.5) { off(e, pages.length + 1); box[1] = to; }
    }
    // What a box left where a printer cuts is said.
    const cuts = l => (pages.length && margin + top + l.from - y < edge / 3) || (!last && !asked && margin + room - top - (l.to - y) < edge / 3);
    if (rim && mine.some(l => l.to <= to + 0.5 && cuts(l))) notes.edge = true;
    on = !asked && !torn(to);
    pages.push({ strips, from: y, end: to, top, links: [], targets: {} });
    if (last) break;
    y = next(line ? line[1] : to);
  }
  // The page that shows this height, and how far down.
  const holds = y => pages.find(p => y >= p.from - 1 && y < p.end), down = (page, y) => y - page.from + page.top;
  for (const [address, x, top, bottom, width] of links) {
    const page = holds((top + bottom) / 2);
    if (!page) continue;
    const box = [x, down(page, top), width, bottom - top];
    if (/^(https?:|mailto:|tel:)/i.test(address)) page.links.push({ address, box });
    const target = address.startsWith('#') && document.getElementById(address.slice(1));
    if (!target) continue;
    const y = place(target.getBoundingClientRect())[0], there = holds(y + 1);
    if (there) { there.targets[target.id] = down(there, y); page.links.push({ target: target.id, box }); }
  }
  pen.fillStyle = '#fff'; pen.fillRect(0, 0, 1, 1); pen.fillStyle = paint; pen.fillRect(0, 0, 1, 1);
  return { pages, notes, layers, numbered: counted.fixed && !counted.own, title: document.title, paint: Array.from(pen.getImageData(0, 0, 1, 1).data) };
})
"""#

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
  if (wrong) return { fault: (wrong.textContent.match(/error on line[^\n]*/) || ['it cannot be read'])[0] };
  if (d.documentElement.localName !== 'svg' || d.documentElement.namespaceURI !== 'http://www.w3.org/2000/svg') return { fault: '' };
}
const load = i => i.complete ? i : new Promise(r => { i.addEventListener('load', () => r(i)); i.addEventListener('error', () => r(i)); });
// A lazy picture waits to be scrolled to, which never happens here.
for (const i of document.images) i.loading = 'eager';
const pictures = await Promise.all(Array.from(document.images).filter(i => i.getAttribute('src') || i.getAttribute('srcset')).map(load));
const behind = new Set();
for (const e of document.querySelectorAll('*')) for (const m of getComputedStyle(e).backgroundImage.matchAll(/url\("([^"]+)"\)/g)) behind.add(m[1]);
for (const address of behind) { const i = new Image(); i.src = address; pictures.push(await load(i)); }
// In a <picture> or a srcset the address tried is not the one in src.
const broken = pictures.filter(i => !i.naturalWidth).map(i => i.currentSrc || i.src).filter(a => /^(sandy-doc|data):/.test(a));
if (document.documentElement.scrollWidth > innerWidth) for (const i of document.images) if (i.getBoundingClientRect().right > innerWidth) {
  i.style.setProperty('max-width', '100%', 'important');
  i.style.setProperty('height', 'auto', 'important');
}
return { broken };
"""#

// The words down to this height that are there to be seen, each with whether it is
// fixed to the page and where it begins and ends, as [x, y, width, height].
let words = #"""
((until, margin) => {
  const found = [], views = new Map(), range = document.createRange(), root = document.documentElement;
  // The part of the page where what is in an element can show.
  const view = e => {
    if (e === root || !e) return [0, 0, innerWidth, Infinity];
    if (!views.has(e)) {
      const r = e.getBoundingClientRect(), [a, b, c, d] = view(e.parentElement);
      views.set(e, getComputedStyle(e).overflow === 'visible' || e === document.body ? [a, b, c, d] : [Math.max(a, r.left), Math.max(b, r.top), Math.min(c, r.right), Math.min(d, r.bottom)]);
    }
    return views.get(e);
  };
  const texts = document.createTreeWalker(document.body || root, NodeFilter.SHOW_TEXT);
  for (let t; found.length < 5000 && (t = texts.nextNode());) {
    const e = t.parentElement;
    if (!/[\p{L}\p{N}]/u.test(t.data) || e.closest('svg')) continue;
    range.selectNodeContents(t);
    if (!(range.getBoundingClientRect().top + scrollY < until)) continue;
    // Letters without a colour are filled with a background, which is no text here.
    const s = getComputedStyle(e);
    if (/^rgba.*, 0\)$/.test(s.webkitTextFillColor) || s.visibility !== 'visible' || (e.checkVisibility && !e.checkVisibility({ opacityProperty: true }))) continue;
    // On a sheet what is fixed may also show in the margin.
    const fixed = !!e.closest('[data-sandy-fixed]'), [a, b, c, d] = fixed ? [0, -margin, innerWidth, innerHeight + margin] : view(e);
    // A number on a key is a picture, which has no colour to take away.
    for (const word of t.data.matchAll(/[\p{L}\p{N}](?![\uFE0F\u20E3])[\p{L}\p{M}\p{N}]*/gu)) {
      range.setStart(t, word.index); range.setEnd(t, word.index + word[0].length);
      for (const r of range.getClientRects()) {
        if (!r.width || r.left < a - 1 || r.right > c + 1 || r.top < b - 1 || r.bottom > d + 1) continue;
        // About a letter at each end is looked for: something may cover half a word.
        const letter = r.height * 0.6 + (parseFloat(s.letterSpacing) || 0), at = [r.top + scrollY, Math.min(r.width, letter), r.height];
        found.push([word[0], fixed, [r.left, ...at], [r.right - at[1], ...at]]);
      }
    }
  }
  return found;
})
"""#
// Every look at a page adds this when its words are to be left out.
let speechless = " *:not(#sandy#sandy) { -webkit-text-fill-color: transparent !important; -webkit-text-stroke-color: transparent !important; text-shadow: none !important }"

// A picture of this size, white where nothing is drawn.
func bitmap(_ width: Int, _ height: Int, _ draw: (CGContext) -> Void) -> NSBitmapImageRep {
    guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
          let g = NSGraphicsContext(bitmapImageRep: rep) else { fail("no picture") }
    NSGraphicsContext.current = g
    NSColor.white.setFill(); NSRect(x: 0, y: 0, width: width, height: height).fill()
    draw(g.cgContext)
    g.flushGraphics()
    return rep
}
func bitmap(_ page: PDFPage) -> NSBitmapImageRep {
    let box = page.bounds(for: .mediaBox)
    return bitmap(Int(box.width), Int(box.height)) { page.draw(with: .mediaBox, to: $0) }
}
// Whether nothing shows on it.
func white(_ rep: NSBitmapImageRep) -> Bool {
    let p = rep.bitmapData!
    return stride(from: 0, to: rep.pixelsHigh, by: 2).allSatisfy { y in stride(from: y * rep.bytesPerRow, to: y * rep.bytesPerRow + rep.pixelsWide * 4, by: 8).allSatisfy { p[$0] >= 250 && p[$0 + 1] >= 250 && p[$0 + 2] >= 250 } }
}
// Whether two pictures differ inside this part, counted from the top left.
func differ(_ one: NSBitmapImageRep, _ other: NSBitmapImageRep, _ part: CGRect) -> Bool {
    let r = part.intersection(CGRect(x: 0, y: 0, width: one.pixelsWide, height: one.pixelsHigh)).integral, p = one.bitmapData!, q = other.bitmapData!
    return !r.isEmpty && (Int(r.minY)..<min(Int(r.maxY), one.pixelsHigh)).contains { y in
        (y * one.bytesPerRow + Int(r.minX) * 4..<y * one.bytesPerRow + min(Int(r.maxX), one.pixelsWide) * 4).contains { abs(Int(p[$0]) - Int(q[$0])) > 4 }
    }
}

final class Maker: NSObject, WKNavigationDelegate, WKUIDelegate {
    var web: WKWebView!, window: NSWindow!
    let files = Files()
    var first = true, finished = false
    var notes = [String: Any]()
    var timer: DispatchSourceTimer?
    // The colour of the sheets, and what is fixed to every one of them: what lies
    // under the content and what lies over it, taken anew for each sheet when
    // it counts the pages.
    var paint = CGColor.white, layers = [String](), numbered = false, fixed = [String: CGPDFPage]()
    // The first sheets once more without their words: a word that makes no
    // difference there does not show.
    var found = [[Any]](), wordless: NSMutableData?
    let checked = 3
    func start() {
        let rules = #"[{"trigger":{"url-filter":".*"},"action":{"type":"block"}},{"trigger":{"url-filter":"^sandy-doc:"},"action":{"type":"ignore-previous-rules"}},{"trigger":{"url-filter":"^data:"},"action":{"type":"ignore-previous-rules"}}]"#
        let store = URL(fileURLWithPath: ProcessInfo.processInfo.environment["TMPDIR"] ?? NSTemporaryDirectory()).appendingPathComponent("rules")
        guard let rs = WKContentRuleListStore(url: store) else { fail("no rule store") }
        rs.compileContentRuleList(forIdentifier: "offline", encodedContentRuleList: rules) { list, error in
            guard let list = list else { fail("no network rule: \(String(describing: error))") }
            let c = WKWebViewConfiguration()
            let data = WKWebsiteDataStore.nonPersistent()
            if #available(macOS 14.0, *) {
                // What still gets to the network process goes to a closed port, unless it
                // is meant for this computer itself.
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
            let frame = NSRect(x: 0, y: 0, width: width, height: screen)
            self.web = WKWebView(frame: frame, configuration: c)
            if !png {
                self.web.mediaType = "print"
                // The sheets have their colour from here, and strips lie on them.
                if self.web.responds(to: NSSelectorFromString("_setDrawsBackground:")) { self.web.setValue(false, forKey: "drawsBackground") }
            }
            // 100vh stays the screen of a picture, also when that is made taller.
            let units = NSSelectorFromString("_setViewportSizeForCSSViewportUnits:")
            if png, self.web.responds(to: units) {
                typealias SetSize = @convention(c) (AnyObject, Selector, CGSize) -> Void
                unsafeBitCast(self.web.method(for: units), to: SetSize.self)(self.web, units, frame.size)
            }
            self.web.navigationDelegate = self
            self.web.uiDelegate = self
            self.window = NSWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
            self.window.contentView = self.web
            // Not on the main thread, which drawing can keep busy for long.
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
    func webViewWebContentProcessDidTerminate(_ w: WKWebView) { fail("macOS ended the process that lays pages out before this one was done; if a page of one line fails too, the fault is not in the page", 3) }
    func webView(_ w: WKWebView, didFail n: WKNavigation!, withError e: Error) { fail("load: " + e.localizedDescription) }
    func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) { fail("load: " + e.localizedDescription) }
    func webView(_ w: WKWebView, didFinish n: WKNavigation!) {
        if finished { return }; finished = true
        // What moves inside a drawing has its own clock: after a day it is over.
        web.evaluateJavaScript("{ const s = document.createElement('style'); s.textContent = '\(still)'; document.head.prepend(s); for (const e of document.querySelectorAll('svg')) if (!e.ownerSVGElement) e.setCurrentTime(86400); }", in: nil, in: .defaultClient) { _ in }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
            self.web.evaluateJavaScript(outside, in: nil, in: .defaultClient) { r in
                if case .success(let v) = r, let found = v as? [String] { found.forEach { refuse($0, $0.lowercased().hasPrefix("file:") ? elsewhere : offline) } }
                if png { self.settled() } else { self.chosen() }
            }
        }
    }
    // The paper of a PDF: what the page asks for, or else what the tool was given.
    func chosen() {
        web.evaluateJavaScript(sheet, in: nil, in: .defaultClient) { r in
            guard case .success(let v) = r, let asked = v as? [String: Any] else { fail("the page could not be read: \(r)") }
            func points(_ name: String) -> CGFloat? { (asked[name] as? NSNumber).map { CGFloat($0.doubleValue) } }
            if let w = points("width"), let h = points("height") { paper = NSSize(width: min(max(w, 100), 3000), height: min(max(h, 100), 3000)) }
            else if let name = asked["name"] as? String, let known = papers.first(where: { $0.0.lowercased() == name }) { paper = NSSize(width: known.1, height: known.2) }
            if let turned = asked["turned"] as? String, (turned == "landscape") != (paper.width > paper.height) { paper = NSSize(width: paper.height, height: paper.width) }
            func side(_ name: String, _ of: CGFloat) -> CGFloat { min(max(points(name) ?? (a[4] == "Film" ? 0 : 40), 0), of / 3) }
            margins = NSEdgeInsets(top: side("top", paper.height), left: side("left", paper.width), bottom: side("bottom", paper.height), right: side("right", paper.width))
            zoomed = asked["letters"] as? Bool ?? false
            self.resize((room().width / pixel).rounded(.up)) { self.settled() }
        }
    }
    // Lays a PDF's page out as wide as this, with 100vh as tall as one page.
    func resize(_ to: CGFloat, _ then: @escaping () -> Void) {
        width = to
        web.pageZoom = zoom
        web.frame = NSRect(x: 0, y: 0, width: width * zoom, height: (room().height / pixel).rounded(.up) * zoom)
        window.setContentSize(web.frame.size)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.1, execute: then)
    }
    func settled() {
        web.callAsyncJavaScript(settle, arguments: ["drawing": svg ? decoded(source) : NSNull()], in: nil, in: .defaultClient) { r in
            guard case .success(let v) = r, let found = v as? [String: Any] else { fail("the page could not be read: \(r)") }
            if let fault = found["fault"] as? String {
                if fault.isEmpty { fail("the drawing is not valid SVG: its first tag has to be <svg xmlns=\"http://www.w3.org/2000/svg\" ...>", 3) }
                FileHandle.standardOutput.write(try! JSONSerialization.data(withJSONObject: ["fault": String(fault.prefix(200))])); exit(0)
            }
            for a in found["broken"] as? [String] ?? [] {
                let kind = (a as NSString).pathExtension.lowercased()
                refuse(a, a.hasPrefix("data:") ? "the data in it is not a picture; name a file of this job instead"
                    : kind == "svg" ? "not a drawing that shows: its <svg> tag needs xmlns=\"http://www.w3.org/2000/svg\", and & is written &amp;"
                    : "the file is damaged or not really a picture; leave it out and tell the person")
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { if png { self.size { height, _ in self.picture(height) } } else { self.fit(width, 1) } }
        }
    }
    func size(_ then: @escaping (CGFloat, CGFloat) -> Void) {
        web.evaluateJavaScript("[Math.ceil(Math.max(document.documentElement.getBoundingClientRect().height, document.body ? document.body.getBoundingClientRect().top + document.body.scrollHeight : 0)), Math.ceil(document.documentElement.scrollWidth)]") { v, e in
            guard let n = v as? [NSNumber] else { fail("could not measure: \(String(describing: e))") }
            then(CGFloat(n[0].doubleValue), CGFloat(n[1].doubleValue))
        }
    }
    // Makes the whole page smaller until the widest thing in it fits.
    func fit(_ holds: CGFloat, _ round: Int) {
        web.evaluateJavaScript(unrolled, in: nil, in: .defaultClient) { r in
            guard case .success(let v) = r, let wide = (v as? NSNumber).map({ CGFloat($0.doubleValue) }) else { fail("could not measure: \(r)") }
            if wide > width + 1 {
                if wide * smallest > holds || round > 4 { fail("too wide for the paper: something is \(Int(wide)) pixels wide and a page holds \(Int(holds)); give it max-width:100% or a smaller width, and let long text wrap\(paper.width > paper.height ? "" : ", or use landscape")", 3) }
                pixel = 0.75 * holds / wide
                self.resize(wide) { self.fit(holds, round + 1) }
                return
            }
            // A few pixels are nobody's concern.
            if holds < width * 0.95 { self.notes = ["shrunk": Int(holds / width * 100), "wide": Int(width), "holds": Int(holds)] }
            self.web.callAsyncJavaScript(mend, arguments: ["room": room().height / pixel, "fading": self.files.fading], in: nil, in: .defaultClient) { r in
                guard case .success(let v) = r, let found = v as? [String: Any] else { fail("the page could not be drawn: \(r)") }
                self.notes.merge(found) { a, _ in a }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { self.cut() }
            }
        }
    }
    func cut() {
        size { height, _ in
            if height * pixel > room().height * CGFloat(maxPages) { fail("too long: more than \(maxPages) pages", 3) }
            self.web.evaluateJavaScript(paginate + "(\(room().height / pixel), \(margins.top / pixel), \(40 / pixel), \(1 / zoom))", in: nil, in: .defaultClient) { r in
                guard case .success(let v) = r, let cut = v as? [String: Any], let pages = cut["pages"] as? [[String: Any]] else { fail("pages: \(r)") }
                if pages.count > maxPages { fail("too long: more than \(maxPages) pages", 3) }
                self.notes.merge(cut["notes"] as? [String: Any] ?? [:]) { a, _ in a }
                let paint = (cut["paint"] as? [NSNumber] ?? []).map { CGFloat($0.doubleValue) / 255 }
                self.paint = CGColor(srgbRed: paint[0], green: paint[1], blue: paint[2], alpha: 1)
                self.layers = cut["layers"] as? [String] ?? []
                self.numbered = cut["numbered"] as? Bool ?? false
                let end = pages[min(pages.count, self.checked) - 1]["end"]!
                self.web.evaluateJavaScript(words + "(\(end), \(margins.top / pixel))", in: nil, in: .defaultClient) { r in
                    self.found = (try? r.get()) as? [[Any]] ?? []
                    var all = CGRect(origin: .zero, size: paper)
                    guard let pdf = CGContext(out as CFURL, mediaBox: &all, [kCGPDFContextTitle: cut["title"] as? String ?? ""] as CFDictionary) else { fail("no PDF was made") }
                    self.compose(pages, 0, pdf)
                }
            }
        }
    }
    // Asked for a size, WebKit lays the page out by the new rule at once. Without
    // that it takes the next strip with the page's old background in it.
    func look(_ rule: String) {
        web.evaluateJavaScript("{ const s = document.querySelector('style[data-sandy]') || document.head.appendChild(document.createElement('style')); s.dataset.sandy = ''; s.textContent = '\(rule)\(wordless == nil ? "" : speechless)'; document.documentElement.offsetHeight }", in: nil, in: .defaultClient) { _ in }
    }
    // What is fixed and lies under or over the content, and all that is inside.
    func pinned(_ which: String) -> String {
        "[data-sandy-fixed\(which)], [data-sandy-fixed\(which)] *"
    }
    // Takes each of these layers by itself, the page's number set if it asks. What
    // is fixed may lie in the margins, so the whole paper is taken, and the sheet
    // between its margins is what it is fixed to.
    func take(_ which: [String], _ count: String, _ then: @escaping () -> Void) {
        guard let one = which.first else { then(); return }
        let sheet = "html { width: \(width)px !important; height: \(web.frame.height / zoom)px !important; transform: translate(\(margins.left / pixel)px, \(margins.top / pixel)px) !important }"
        look("* { visibility: hidden !important } \(pinned("=" + one)) { visibility: visible !important } html, body { background: none !important } \(sheet) \(count)")
        strip(CGRect(x: 0, y: 0, width: (paper.width / pixel * zoom).rounded(.up), height: (paper.height / pixel * zoom).rounded(.up))) { layer in
            self.fixed[one] = layer
            self.take(Array(which.dropFirst()), count, then)
        }
    }
    // Draws one sheet, and then the next one.
    func compose(_ pages: [[String: Any]], _ page: Int, _ pdf: CGContext) {
        if page == (wordless == nil ? pages.count : min(pages.count, checked)) {
            pdf.closePDF()
            if wordless != nil { drawn(pages); return }
            let data = NSMutableData()
            var all = CGRect(origin: .zero, size: paper)
            guard let bare = CGDataConsumer(data: data).flatMap({ CGContext(consumer: $0, mediaBox: &all, nil) }) else { fail("no PDF was made") }
            wordless = data
            compose(pages, 0, bare)
            return
        }
        let count = numbered ? "html { counter-reset: page \(page + 1) pages \(pages.count) !important }" : ""
        take(page == 0 || numbered ? layers : [], count) {
            // What is fixed is drawn by itself, and the sheet has its colour.
            let hidden = (self.layers.isEmpty ? "" : self.pinned("") + ", ") + "[data-sandy-off~=\"\(page)\"]"
            self.look("\(hidden) { visibility: hidden !important } html, body { background-color: transparent !important }")
            pdf.beginPDFPage(nil); pdf.setFillColor(self.paint); pdf.fill(CGRect(origin: .zero, size: paper))
            if let under = self.fixed["under"] { self.lay(under, -margins.left / pixel * zoom, -margins.top / pixel * zoom, pdf) }
            self.draw(pages, page, 0, pdf)
        }
    }
    // A part of the laid-out page, as a PDF of its own.
    func strip(_ rect: CGRect, _ then: @escaping (CGPDFPage) -> Void) {
        let c = WKPDFConfiguration(); c.rect = rect
        web.createPDF(configuration: c) { r in
            guard case .success(let data) = r, let from = CGDataProvider(data: data as CFData).flatMap({ CGPDFDocument($0) }), let page = from.page(at: 1) else { fail("no PDF was made: \(r)") }
            then(page)
        }
    }
    func lay(_ piece: CGPDFPage, _ x: CGFloat, _ y: CGFloat, _ pdf: CGContext) {
        let box = piece.getBoxRect(.mediaBox)
        pdf.saveGState()
        pdf.translateBy(x: margins.left, y: paper.height - margins.top)
        pdf.scaleBy(x: pixel / zoom, y: pixel / zoom)
        pdf.translateBy(x: x, y: -y - box.height)
        pdf.clip(to: box)
        pdf.drawPDFPage(piece)
        pdf.restoreGState()
    }
    // Draws one strip onto its sheet, and then the next one.
    func draw(_ pages: [[String: Any]], _ page: Int, _ next: Int, _ pdf: CGContext) {
        let strips = pages[page]["strips"] as! [[NSNumber]]
        if next < strips.count {
            // Boxes and lines are painted on whole dots, so the strip is cut there too.
            let s = strips[next].map { CGFloat($0.doubleValue) * zoom }
            let (x, y) = (s[0].rounded(), s[1].rounded())
            strip(CGRect(x: x, y: y, width: (s[0] + s[2]).rounded() - x, height: (s[1] + s[3]).rounded() - y)) { piece in
                self.lay(piece, s[4], s[5].rounded(), pdf)
                self.draw(pages, page, next + 1, pdf)
            }
            return
        }
        if let over = fixed["over"] { lay(over, -margins.left / pixel * zoom, -margins.top / pixel * zoom, pdf) }
        for link in pages[page]["links"] as? [[String: Any]] ?? [] {
            let b = (link["box"] as! [NSNumber]).map { CGFloat($0.doubleValue) * pixel }
            let box = CGRect(x: margins.left + b[0], y: paper.height - margins.top - b[1] - b[3], width: b[2], height: b[3])
            if let address = link["address"] as? String { if let url = URL(string: address) { pdf.setURL(url as CFURL, for: box) } }
            else if let name = link["target"] as? String { pdf.setDestination(name as CFString, for: box) }
        }
        for (name, y) in pages[page]["targets"] as? [String: NSNumber] ?? [:] {
            pdf.addDestination(name as CFString, at: CGPoint(x: 0, y: paper.height - margins.top - CGFloat(y.doubleValue) * pixel))
        }
        pdf.endPDFPage()
        compose(pages, page + 1, pdf)
    }
    // Notes the words that are the same dots with and without them.
    func unseen(_ dots: [(NSBitmapImageRep, NSBitmapImageRep)], _ place: (Bool, CGRect) -> (Int, CGRect)?) {
        let hidden = found.filter { word in
            word[2...].contains { end in
                let r = (end as! [NSNumber]).map { CGFloat($0.doubleValue) }
                guard let (at, part) = place(word[1] as! Bool, CGRect(x: r[0], y: r[1], width: r[2], height: r[3])) else { return false }
                return !differ(dots[at].0, dots[at].1, part)
            }
        }
        if !hidden.isEmpty { notes["unseen"] = hidden.prefix(8).map { String(($0[0] as! String).prefix(40)) }.joined(separator: " ") }
    }
    func drawn(_ pages: [[String: Any]]) {
        guard let pdf = PDFDocument(url: out), pdf.pageCount > 0, let bare = PDFDocument(data: wordless! as Data) else { fail("no PDF was made") }
        let ends = pages.map { page in ["from", "end", "top"].map { CGFloat((page[$0] as! NSNumber).doubleValue) } }
        unseen((0..<bare.pageCount).map { (bitmap(pdf.page(at: $0)!), bitmap(bare.page(at: $0)!)) }) { fixed, r in
            guard let at = fixed ? 0 : ends.prefix(bare.pageCount).firstIndex(where: { r.midY >= $0[0] - 1 && r.midY < $0[1] }) else { return nil }
            let y = fixed ? r.minY : r.minY - ends[at][0] + ends[at][2]
            return (at, CGRect(x: margins.left + r.minX * pixel, y: margins.top + y * pixel, width: r.width * pixel, height: r.height * pixel))
        }
        let name = papers.first { abs($0.1 - min(paper.width, paper.height)) < 1 && abs($0.2 - max(paper.width, paper.height)) < 1 }.map { "\($0.0) \(paper.width > paper.height ? "landscape" : "portrait")" }
        done(["pages": pdf.pageCount, "paper": name ?? "a size of its own", "width": Int(paper.width.rounded()), "height": Int(paper.height.rounded()), "blank": (0..<pdf.pageCount).allSatisfy { white(bitmap(pdf.page(at: $0)!)) }])
    }
    func done(_ info: [String: Any]) -> Never {
        var i = info.merging(notes) { a, _ in a }
        // WebKit drops these without a word, so the styles are read for them.
        if !png {
            let written = matches(#"<style[^>]*>([\s\S]*?)</style>"#, decoded(source)).map { $0[1] }.joined() + files.styles
            let css = written.replacingOccurrences(of: "/\\*[\\s\\S]*?\\*/", with: "", options: .regularExpression)
            i["boxes"] = !matches(#"@(top|bottom|left|right)-(left|center|right|top|middle|bottom)(-corner)?\s*\{"#, css).isEmpty
            i["selected"] = !matches(#"@page\s*[^\s{]"#, css).isEmpty
        }
        i["refused"] = refused
        let loaded = files.loaded.filter { file in !named.contains { $0 == file || $0.removingPercentEncoding == file } }
        i["loaded"] = Array(loaded.prefix(10)); i["more"] = loaded.count - 10; i["watched"] = watch(web)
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
    func snapshot(_ height: CGFloat, _ first: NSBitmapImageRep? = nil) {
        let whole = NSRect(x: 0, y: 0, width: width, height: height), s = WKSnapshotConfiguration()
        s.rect = whole
        web.takeSnapshot(with: s) { image, error in
            guard let image = image else { fail("no picture: \(String(describing: error))") }
            let rep = bitmap(Int(width), Int(height)) { _ in image.draw(in: whole) }
            if let first = first {
                // Where the picture ends too early is said already.
                self.unseen([(first, rep)]) { _, r in r.maxY > height && self.notes["tall"] != nil ? nil : (0, r) }
                self.done(["width": Int(width), "height": Int(height), "blank": white(first)])
            }
            guard let data = rep.representation(using: .png, properties: [:]) else { fail("no picture") }
            do { try data.write(to: out) } catch { fail("write: \(error.localizedDescription)") }
            self.web.evaluateJavaScript(words + "(\(height), 0)", in: nil, in: .defaultClient) { r in
                self.found = (try? r.get()) as? [[Any]] ?? []
                // From here the words are left out.
                self.wordless = NSMutableData()
                self.look("")
                self.snapshot(height, rep)
            }
        }
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let m = Maker(); m.start()
// Not on the main thread, which drawing can keep busy for ever. It also ends a
// helper whose program was killed.
DispatchQueue.global().asyncAfter(deadline: .now() + 30) { fail("took too long", 4) }
app.run()

// A separate invocation receives only the rendered PDF and an optional soundtrack.
func makeFilm(pdf path: String, sound: String, output: String, seconds: Double) {
    // It also ends a helper whose program was killed.
    DispatchQueue.global().asyncAfter(deadline: .now() + 900) { fail("took too long", 4) }
    guard seconds.isFinite, (0.5...60).contains(seconds), let pdf = PDFDocument(url: URL(fileURLWithPath: path)), pdf.pageCount > 0, pdf.pageCount <= 200, Double(pdf.pageCount) * seconds <= 600, let first = pdf.page(at: 0) else { fail("film needs 1 to 200 sheets and at most 10 minutes") }
    let frames = Int((seconds * Double(pdf.pageCount) * 25).rounded())
    let duration = CMTime(value: Int64(frames), timescale: 25)
    let box = first.bounds(for: .mediaBox)
    guard box.width > 0, box.height > 0 else { fail("the PDF has an invalid sheet size") }
    let scale = 1920 / max(box.width, box.height)
    let w = max(2, Int(box.width * scale) / 2 * 2), h = max(2, Int(box.height * scale) / 2 * 2)
    let url = URL(fileURLWithPath: output)
    let writer: AVAssetWriter
    do { writer = try AVAssetWriter(outputURL: url, fileType: .mp4) } catch { fail("film writer: \(error)") }
    let video = AVAssetWriterInput(mediaType: .video, outputSettings: [AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: w, AVVideoHeightKey: h,
        // Said in the file, or players guess and show other colours.
        AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2, AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2]])
    let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: video, sourcePixelBufferAttributes: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32ARGB, kCVPixelBufferWidthKey as String: w, kCVPixelBufferHeightKey as String: h])
    guard writer.canAdd(video) else { fail("video cannot be written") }; writer.add(video)
    var reader: AVAssetReader?
    var audioOutput: AVAssetReaderOutput?
    var audioInput: AVAssetWriterInput?
    var soundSeconds = 0.0
    if sound != "-" {
        let asset = AVURLAsset(url: URL(fileURLWithPath: sound))
        guard let track = asset.tracks(withMediaType: .audio).first, asset.duration.isNumeric, asset.duration.seconds > 0 else { fail("sound must be a readable sound file") }
        soundSeconds = asset.duration.seconds
        do { reader = try AVAssetReader(asset: asset) } catch { fail("sound cannot be read") }
        let output = AVAssetReaderAudioMixOutput(audioTracks: [track], audioSettings: [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 44100, AVNumberOfChannelsKey: 2, AVLinearPCMBitDepthKey: 16, AVLinearPCMIsFloatKey: false, AVLinearPCMIsNonInterleaved: false])
        if asset.duration > duration {
            let mix = AVMutableAudioMix(), parameters = AVMutableAudioMixInputParameters(track: track)
            let fade = min(2.0, duration.seconds)
            parameters.setVolumeRamp(fromStartVolume: 1, toEndVolume: 0, timeRange: CMTimeRange(start: CMTimeSubtract(duration, CMTime(seconds: fade, preferredTimescale: 600)), duration: CMTime(seconds: fade, preferredTimescale: 600)))
            mix.inputParameters = [parameters]; output.audioMix = mix
        }
        guard let reader = reader, reader.canAdd(output) else { fail("sound cannot be read") }
        reader.add(output); reader.timeRange = CMTimeRange(start: .zero, duration: CMTimeMinimum(asset.duration, duration))
        let input = AVAssetWriterInput(mediaType: .audio, outputSettings: [AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 44100, AVNumberOfChannelsKey: 2, AVEncoderBitRateKey: 128000])
        guard writer.canAdd(input) else { fail("sound cannot be added: \(String(describing: writer.error))") }; writer.add(input)
        audioOutput = output; audioInput = input
    }
    guard writer.startWriting() else { fail("film cannot start: \(String(describing: writer.error))") }
    guard reader?.startReading() ?? true else { fail("sound cannot start: \(String(describing: reader?.error))") }
    writer.startSession(atSourceTime: .zero)
    let group = DispatchGroup()
    group.enter()
    let videoQueue = DispatchQueue(label: "film.video")
    var frame = 0
    var lastPage = -1
    var still: CVPixelBuffer?
    var overviews: [CGContext] = []
    video.requestMediaDataWhenReady(on: videoQueue) {
        while video.isReadyForMoreMediaData && frame < frames {
            let number = min(pdf.pageCount - 1, Int(Double(frame) / 25 / seconds))
            if number != lastPage {
                var buffer: CVPixelBuffer?
                guard let pool = adaptor.pixelBufferPool, CVPixelBufferPoolCreatePixelBuffer(nil, pool, &buffer) == kCVReturnSuccess, let buffer = buffer, let page = pdf.page(at: number) else { fail("film frame cannot be made") }
                CVPixelBufferLockBaseAddress(buffer, [])
                guard let context = CGContext(data: CVPixelBufferGetBaseAddress(buffer), width: w, height: h, bitsPerComponent: 8, bytesPerRow: CVPixelBufferGetBytesPerRow(buffer), space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue) else { fail("film frame cannot be drawn") }
                context.setFillColor(NSColor.white.cgColor); context.fill(CGRect(x: 0, y: 0, width: w, height: h))
                let bounds = page.bounds(for: .mediaBox)
                let factor = min(CGFloat(w) / bounds.width, CGFloat(h) / bounds.height)
                context.translateBy(x: (CGFloat(w) - bounds.width * factor) / 2, y: (CGFloat(h) - bounds.height * factor) / 2)
                context.scaleBy(x: factor, y: factor)
                context.translateBy(x: -bounds.origin.x, y: -bounds.origin.y)
                page.draw(with: .mediaBox, to: context)
                // Up to twelve sheets on a picture, in rows of three, for a look at them.
                if number < 36, let image = context.makeImage() {
                    let row = (number % 12) / 3, gap = 8, cw = 640 * w / 1920, ch = 640 * h / 1920
                    if number % 12 == 0 {
                        let rows = (min(12, pdf.pageCount - number) + 2) / 3
                        guard let overview = CGContext(data: nil, width: 3 * (cw + gap) + gap, height: rows * (ch + gap) + gap, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue) else { fail("the sheets cannot be drawn") }
                        overview.setFillColor(gray: 0.5, alpha: 1); overview.fill(CGRect(x: 0, y: 0, width: overview.width, height: overview.height))
                        overviews.append(overview)
                    }
                    let overview = overviews[number / 12]
                    overview.interpolationQuality = .high
                    overview.draw(image, in: CGRect(x: gap + number % 3 * (cw + gap), y: overview.height - (row + 1) * (ch + gap), width: cw, height: ch))
                }
                CVPixelBufferUnlockBaseAddress(buffer, [])
                still = buffer; lastPage = number
            }
            guard let buffer = still else { fail("film frame cannot be made") }
            guard adaptor.append(buffer, withPresentationTime: CMTime(value: Int64(frame), timescale: 25)) else { fail("film frame cannot be written") }
            frame += 1
        }
        if frame == frames { video.markAsFinished(); group.leave() }
    }
    if let audioInput = audioInput, let audioOutput = audioOutput {
        group.enter()
        audioInput.requestMediaDataWhenReady(on: DispatchQueue(label: "film.audio")) {
            while audioInput.isReadyForMoreMediaData {
                guard let sample = audioOutput.copyNextSampleBuffer() else { audioInput.markAsFinished(); group.leave(); return }
                guard audioInput.append(sample) else { fail("sound cannot be written: \(String(describing: writer.error))") }
            }
        }
    }
    group.wait()
    writer.endSession(atSourceTime: duration)
    let finished = DispatchSemaphore(value: 0)
    writer.finishWriting { finished.signal() }; finished.wait()
    guard writer.status == .completed, reader == nil || reader?.status != .failed else { fail("film could not be finished") }
    let result = AVURLAsset(url: url)
    guard result.isPlayable, let track = result.tracks(withMediaType: .video).first, track.timeRange.duration.isNumeric, track.timeRange.duration.seconds > 0 else { fail("the finished film cannot be opened") }
    let size = track.naturalSize.applying(track.preferredTransform)
    guard abs(size.width) >= 2, abs(size.height) >= 2, abs(size.width) <= 1920, abs(size.height) <= 1920, Int(abs(size.width)) % 2 == 0, Int(abs(size.height)) % 2 == 0 else { fail("the finished film has an invalid size") }
    let hasSound = !result.tracks(withMediaType: .audio).isEmpty
    guard sound == "-" || hasSound else { fail("the finished film has no sound track") }
    for (i, overview) in overviews.enumerated() {
        guard let image = overview.makeImage(), let jpeg = NSBitmapImageRep(cgImage: image).representation(using: .jpeg, properties: [.compressionFactor: 0.8]), (try? jpeg.write(to: url.deletingLastPathComponent().appendingPathComponent("sheets-\(i).jpg"))) != nil else { fail("the sheets cannot be drawn") }
    }
    let info: [String: Any] = ["seconds": track.timeRange.duration.seconds, "width": abs(size.width), "height": abs(size.height), "sound": soundSeconds]
    guard let data = try? JSONSerialization.data(withJSONObject: info), let text = String(data: data, encoding: .utf8) else { fail("film information cannot be read") }
    print(text)
}
