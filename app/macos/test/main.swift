// Tries what SandyMac.swift does without the app and without a person: drops
// and pastes on pasteboards of their own names, never the general one.
// Run: app/macos/test/run.sh. Each check names its origin (docs/real-cases.md).

import Cocoa
import FlutterMacOS

var failed = 0
func check(_ ok: Bool, _ what: String) {
  print(ok ? "ok    \(what)" : "FAIL  \(what)")
  if !ok { failed += 1 }
}

let files = FileManager.default
let work = files.temporaryDirectory.appendingPathComponent("sandy-mac-test-\(UUID().uuidString)")
try! files.createDirectory(at: work, withIntermediateDirectories: true)

func made(_ name: String, _ data: Data) -> URL {
  let url = work.appendingPathComponent(name)
  try! data.write(to: url)
  return url
}

var boards: [NSPasteboard] = []
func board() -> NSPasteboard {
  let board = NSPasteboard(name: .init("dev.sandyagent.test.\(UUID().uuidString)"))
  board.clearContents()
  boards.append(board)
  return board
}

/// What AppKit hands to a drag destination.
final class Drag: NSObject, NSDraggingInfo {
  let draggingPasteboard: NSPasteboard
  init(_ board: NSPasteboard) { draggingPasteboard = board }
  var draggingDestinationWindow: NSWindow? { nil }
  var draggingSourceOperationMask: NSDragOperation { .copy }
  var draggingLocation: NSPoint { .zero }
  var draggedImageLocation: NSPoint { .zero }
  var draggedImage: NSImage? { nil }
  var draggingSource: Any? { nil }
  var draggingSequenceNumber: Int { 1 }
  var draggingFormation: NSDraggingFormation = .none
  var animatesToDestination = false
  var numberOfValidItemsForDrop = 0
  var springLoadingHighlight: NSSpringLoadingHighlight { .none }
  func slideDraggedImage(to screenPoint: NSPoint) {}
  func enumerateDraggingItems(
    options enumOpts: NSDraggingItemEnumerationOptions, for view: NSView?,
    classes classArray: [AnyClass], searchOptions: [NSPasteboard.ReadingOptionKey: Any],
    using block: @escaping (NSDraggingItem, Int, UnsafeMutablePointer<ObjCBool>) -> Void
  ) {}
  func resetSpringLoading() {}
}

let inbox = Inbox()
inbox.folder = work.appendingPathComponent("inbox")
let desk = DropDesk(inbox)
var news: [[String: Any]] = []
desk.send = { news.append($0) }

func names(_ value: Any?) -> [String] {
  return (value as? [[String: Any]] ?? []).map { $0["name"] as? String ?? "" }
}

// Use: files and a folder dragged from Finder onto the window.
let letter = made("Aturan ronda.txt", Data("Kumpul di pos pukul 22.00.\n".utf8))
let other = made("Daftar.csv", Data("No,Nama\n1,Ratna\n".utf8))
let folder = work.appendingPathComponent("Foto")
try! files.createDirectory(at: folder, withIntermediateDirectories: true)
var held = board()
held.writeObjects([letter as NSURL, other as NSURL, folder as NSURL])
check(desk.draggingEntered(Drag(held)) == .copy, "files held over the window are taken")
check(news.last?["over"] as? Int == 2, "the number held leaves the folder out")
check(desk.draggingUpdated(Drag(held)) == .copy, "and stays taken while it moves")
desk.draggingExited(Drag(held))
check(news.last?["over"] as? Int == 0, "0 when they leave")
news = []
_ = desk.draggingEntered(Drag(held))
check(desk.performDragOperation(Drag(held)), "a drop is taken")
check(news.count == 4 && news[1]["over"] as? Int == 0, "0 when they drop")
// Use: the folder that came with them is not left out without a word.
check(news.last?["left"] as? Int == 1, "the folder left out is told of")
news.removeLast()
check(names(news.last?["files"]) == ["Aturan ronda.txt", "Daftar.csv"], "the files arrive")
let first = (news.last?["files"] as? [[String: Any]])?.first
check(first?["size"] as? Int == 27, "with their size")

// Use: Finder may hand over a reference to a file instead of its path.
news = []
held = board()
held.declareTypes([.fileURL], owner: nil)
held.setString(
  (letter as NSURL).fileReferenceURL()!.absoluteString, forType: .fileURL)
_ = desk.draggingEntered(Drag(held))
_ = desk.performDragOperation(Drag(held))
check(names(news.last?["files"]) == ["Aturan ronda.txt"], "a referenced file keeps its name")

// Fault: a folder alone.
news = []
held = board()
held.writeObjects([folder as NSURL])
check(desk.draggingEntered(Drag(held)) == [], "a folder is refused")
check(!desk.performDragOperation(Drag(held)) && news.isEmpty, "quietly")

// Use: words dragged from another app.
held = board()
held.setString("pukul 22.00", forType: .string)
check(held.availableType(from: DropDesk.types) == nil, "dragged text is none of the window's types")
check(desk.draggingEntered(Drag(held)) == [], "and is not taken")

// Use: files copied in Finder, which puts their names there as words too.
var copied = board()
copied.writeObjects([letter as NSURL])
copied.addTypes([.string], owner: nil)
copied.setString("Aturan ronda.txt", forType: .string)
var read = readClipboard(copied, inbox)
check(names(read?["files"]) == ["Aturan ronda.txt"] && read?["text"] == nil, "copied files paste as files")

func picture(_ type: NSBitmapImageRep.FileType) -> Data {
  let bitmap = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: 40, pixelsHigh: 30, bitsPerSample: 8, samplesPerPixel: 4,
    hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
  return bitmap.representation(using: type, properties: [:])!
}

// Use: words copied from Word or a web page come with a picture of them.
copied = board()
copied.declareTypes([.string, .html, .png], owner: nil)
copied.setString("Kumpul di pos", forType: .string)
copied.setString("<b>Kumpul</b> di pos", forType: .html)
copied.setData(picture(.png), forType: .png)
read = readClipboard(copied, inbox)
check(read?["text"] as? String == "Kumpul di pos" && read?["files"] == nil, "words win over a picture")
check(read?["html"] as? String == "<b>Kumpul</b> di pos", "with their formatting")

// Use: a copied picture.
copied = board()
copied.declareTypes([.tiff], owner: nil)
copied.setData(picture(.tiff), forType: .tiff)
read = readClipboard(copied, inbox)
let pasted = (read?["files"] as? [[String: Any]])?.first
let path = pasted?["path"] as? String ?? ""
check(path.hasSuffix(".png") && NSImage(contentsOfFile: path) != nil, "a copied picture is a PNG file")
let mode = try? files.attributesOfItem(
  atPath: (path as NSString).deletingLastPathComponent)[.posixPermissions] as? Int
check(mode == 0o700, "in a folder only this user may enter")

check(readClipboard(board(), inbox) == nil, "an empty clipboard is nothing")

// Previews.
func preview(_ url: URL) -> [String: Any]? {
  var answer: [String: Any]?
  var done = false
  previewFile(url.path) {
    answer = $0
    done = true
  }
  let end = Date().addingTimeInterval(20)
  while !done && Date() < end { RunLoop.main.run(until: Date().addingTimeInterval(0.05)) }
  check(done, "a preview of \(url.lastPathComponent) answers")
  return answer
}

func pdf(_ pages: Int) -> Data {
  let data = NSMutableData()
  var box = CGRect(x: 0, y: 0, width: 595, height: 842)
  let context = CGContext(consumer: CGDataConsumer(data: data)!, mediaBox: &box, nil)!
  for page in 1...pages {
    context.beginPDFPage(nil)
    context.setFillColor(CGColor(gray: 0, alpha: 1))
    context.fill(CGRect(x: 50, y: 700, width: 100 * page, height: 40))
    context.endPDFPage()
  }
  context.closePDF()
  return data as Data
}

// Use: a PDF, a photo and a text.
let three = preview(made("tiga.pdf", pdf(3)))
let shown = (three?["picture"] as? FlutterStandardTypedData).map { NSBitmapImageRep(data: $0.data)! }
check(three?["pages"] as? Int == 3, "a PDF has its pages counted")
// Use: the person knows a list or a letter again by what is written at its top.
// The page's only bar begins 50 points in and 700 up, a part of 595x842.
check(
  shown != nil && shown!.pixelsWide >= 196 && shown!.pixelsWide <= 224
    && shown!.pixelsHigh > shown!.pixelsWide,
  "the top of its first page, large (\(shown?.pixelsWide ?? 0)x\(shown?.pixelsHigh ?? 0))")
let corner = shown.flatMap { $0.colorAt(x: $0.pixelsWide / 8, y: $0.pixelsWide / 12) }
check((corner?.redComponent ?? 1) < 0.5, "beginning where it is written")
let photo = preview(made("foto.png", picture(.png)))
check(photo?["picture"] != nil && photo?["pages"] == nil, "a photo is pictured")
check(preview(letter)?["picture"] != nil, "a text is pictured")

// Fault: damaged, empty, huge, strange and missing files.
check(preview(made("rusak.pdf", Data("%PDF-1.7\nnot a page".utf8))) == nil, "a damaged PDF is nil")
check(preview(made("kosong.pdf", Data())) == nil, "an empty file is nil")
check(preview(made("besar.txt", Data(count: 21 * 1024 * 1024))) == nil, "a huge file is nil")
check(preview(made("aneh.zzz", Data([0, 1, 2, 3, 255]))) == nil, "a strange file is nil")
check(preview(work.appendingPathComponent("hilang.pdf")) == nil, "a missing file is nil")
let pipe = work.appendingPathComponent("pipa.txt")
mkfifo(pipe.path, 0o600)
check(preview(pipe) == nil, "a pipe is nil and does not block")

// Fault: after a pause the recognizer starts over and leaves out what was said.
var words = Words()
var one = words.begin()
words.heard(one, "beli beras", ended: false)
check(words.text == "beli beras" && words.settled == 0, "what may change is not settled")
words.heard(one, "Beli beras.", ended: true)
words.heard(one, "lalu", ended: false)
words.heard(one, "lalu minyak", ended: false)
check(words.text == "Beli beras. lalu minyak", "a pause loses nothing")
check(words.settled == "Beli beras.".utf16.count, "what stood before the pause is settled")

// Fault: a recognizer that keeps the whole of it says nothing twice.
words = Words()
one = words.begin()
words.heard(one, "beli beras", ended: true)
words.heard(one, "beli beras dan telur", ended: false)
words.heard(one, "", ended: true)
check(words.text == "beli beras dan telur", "nothing twice, and an empty result takes nothing")

// Fault: the recognizer writes a finished sentence anew, now with a capital and
// a comma.
words = Words()
one = words.begin()
words.heard(one, "halo budi", ended: true)
words.heard(one, "Halo, Budi. Apa kabar", ended: false)
check(words.text == "Halo, Budi. Apa kabar", "a sentence written anew stands once")

// Fault: a task ends at its time limit while the next one already listens.
words = Words()
one = words.begin()
words.heard(one, "satu dua", ended: false)
let two = words.begin()
words.heard(two, "empat", ended: false)
check(words.settled == 0, "words still on their way are not settled")
words.heard(one, "satu dua tiga", ended: true)
words.end(one)
check(words.text == "satu dua tiga empat", "the late words of the old task stand in their place")
check(words.settled == "satu dua tiga".utf16.count, "and are settled")

boards.forEach { $0.releaseGlobally() }
try? files.removeItem(at: work)
print(failed == 0 ? "All passed" : "\(failed) FAILED")
exit(failed == 0 ? 0 : 1)
