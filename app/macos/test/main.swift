// Tries what SandyMac.swift does without the app and without a person: drops
// and pastes on pasteboards of their own names, never the general one.
// Run: app/macos/test/run.sh. Each check names its origin (docs/real-cases.md).

import AVFoundation
import Cocoa
import CryptoKit
import FlutterMacOS

var failed = 0
func check(_ ok: Bool, _ what: String) {
  print(ok ? "ok    \(what)" : "FAIL  \(what)")
  if !ok { failed += 1 }
}

func speechChecks() {
  // Fault, U35: a final callback from a finished task must not replace the
  // words that were already made available for editing.
  var words = Words()
  let piece = words.begin()
  words.heard(piece, "Lima belas ribu", ended: true)
  words.end(piece)
  words.heard(piece, "Lima puluh ribu", ended: true)
  check(words.text == "Lima belas ribu", "a finished piece cannot change")

  // Misuse, U35: a device-only choice cannot turn into a remote request on
  // resume or when a different language happens to be installed.
  let local = SpeechRoute(local: true, allowApple: true)
  check(local == .device && local?.permits(local: false) == false,
        "losing local support stops a local session")
  check(SpeechRoute(local: false, allowApple: false) == nil,
        "a voice cannot leave the device by default")
  check(SpeechRoute(local: false, allowApple: true) == .apple,
        "dictation alone can use an agreed service")
  check(SpeechRoute.matches(Locale(identifier: "id-ID"), "id")
          && !SpeechRoute.matches(Locale(identifier: "en_US"), "id"),
        "a keyboard fallback is not the chosen language")

  // Use, U35: a generated PCM file exercises the actual file reader. No
  // microphone, Speech task, permissions window or speaker is involved.
  func note(_ samples: Int) -> [String: Any] {
    var data = Data("RIFF".utf8)
    func number<T: FixedWidthInteger>(_ n: T) {
      withUnsafeBytes(of: n.littleEndian) { data.append(contentsOf: $0) }
    }
    number(UInt32(36 + samples * 2))
    data.append(Data("WAVEfmt ".utf8))
    number(UInt32(16))
    number(UInt16(1))
    number(UInt16(1))
    number(UInt32(16_000))
    number(UInt32(32_000))
    number(UInt16(2))
    number(UInt16(16))
    data.append(Data("data".utf8))
    number(UInt32(samples * 2))
    data.append(Data(repeating: 0, count: samples * 2))
    let key = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    return [
      "name": "Pesan.WAV", "language": "id", "itemId": "sound", "version": "v2",
      "digest": "sha256:" + key, "bytes": FlutterStandardTypedData(bytes: data),
    ]
  }
  let clip = note(16_000)
  let buffers = try? VoiceNote(clip)?.decode()
  check(buffers?.reduce(0) { $0 + $1.frameLength } == 16_000, "one second is decoded in memory")
  do {
    _ = try VoiceNote(note(55 * 16_000 + 1))?.decode()
    check(false, "an overlong note must not be cut silently")
  } catch VoiceNote.Problem.tooLong {
    check(true, "an overlong note is refused before recognition")
  } catch { check(false, "wrong reason for refusing an overlong note") }

  // Misuse, U09: replacing the bytes after selection must fail before
  // requesting access. So must a malformed or empty selection.
  var changed = clip
  changed["bytes"] = note(8_000)["bytes"]
  check(VoiceNote(changed) == nil, "a different recording cannot reuse this digest")
  check(VoiceNote([:]) == nil, "nothing to read")

  // Fault, U35: cancel then select again. An old result cannot reach the
  // new draft. Recognition here is supplied by the test.
  let reader = VoiceNotes()
  var received: [[String: Any]] = []
  var pending: VoiceNote?
  reader.start(clip, recognize: { pending = $0 }) { received.append($0) }
  reader.cancel()
  reader.start(clip, recognize: { note in
    pending?.heard("old")
    note.heard("lima belas ribu")
    note.heard("late")
  }) { received.append($0) }
  check(received.count == 2 && received.first?["status"] as? String == "cancelled",
        "one answer per request, late results ignored")
  let transcript = received.last?["transcript"] as? [String: String]
  check(transcript?["text"] == "lima belas ribu" && transcript?["language"] == "id"
          && transcript?["version"] == "v2" && transcript?["itemId"] == "sound"
          && transcript?["digest"] == clip["digest"] as? String,
        "the words still name the chosen copy and language")
  reader.start(clip, recognize: { $0.heard("  ") }) { received.append($0) }
  check(received.last?["status"] as? String == "silent", "no words are invented for silence")
}

speechChecks()
if CommandLine.arguments.contains("--speech-only") { exit(failed == 0 ? 0 : 1) }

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
  shown != nil && shown!.pixelsWide >= 150 && shown!.pixelsWide <= 260
    && shown!.pixelsHigh > shown!.pixelsWide,
  "the top of its first page, large (\(shown?.pixelsWide ?? 0)x\(shown?.pixelsHigh ?? 0))")
let corner = shown.flatMap { $0.colorAt(x: $0.pixelsWide / 8, y: $0.pixelsWide / 12) }
check((corner?.redComponent ?? 1) < 0.5, "beginning where it is written")

/// A page of [width] by 540 points with a blue bar at 50 points from the left
/// and a red one at 50 from the right.
func slide(_ width: CGFloat) -> Data {
  let data = NSMutableData()
  var box = CGRect(x: 0, y: 0, width: width, height: 540)
  let context = CGContext(consumer: CGDataConsumer(data: data)!, mediaBox: &box, nil)!
  context.beginPDFPage(nil)
  context.setFillColor(CGColor(red: 0, green: 0, blue: 1, alpha: 1))
  context.fill(CGRect(x: 50, y: 440, width: 60, height: 60))
  context.setFillColor(CGColor(red: 1, green: 0, blue: 0, alpha: 1))
  context.fill(CGRect(x: width - 110, y: 440, width: 60, height: 60))
  context.endPDFPage()
  context.closePDF()
  return data as Data
}

/// A film of one frame, blue on its left half and red on its right.
func film(_ url: URL) {
  let writer = try! AVAssetWriter(outputURL: url, fileType: .mov)
  let input = AVAssetWriterInput(
    mediaType: .video,
    outputSettings: [
      AVVideoCodecKey: AVVideoCodecType.jpeg, AVVideoWidthKey: 320, AVVideoHeightKey: 180,
    ])
  let frames = AVAssetWriterInputPixelBufferAdaptor(
    assetWriterInput: input, sourcePixelBufferAttributes: nil)
  writer.add(input)
  writer.startWriting()
  writer.startSession(atSourceTime: .zero)
  var frame: CVPixelBuffer?
  CVPixelBufferCreate(nil, 320, 180, kCVPixelFormatType_32BGRA, nil, &frame)
  CVPixelBufferLockBaseAddress(frame!, [])
  let row = CVPixelBufferGetBytesPerRow(frame!)
  let bytes = CVPixelBufferGetBaseAddress(frame!)!.assumingMemoryBound(to: UInt8.self)
  for y in 0..<180 {
    for x in 0..<320 {
      let pixel: [UInt8] = x < 160 ? [255, 0, 0, 255] : [0, 0, 255, 255]
      for i in 0..<4 { bytes[y * row + x * 4 + i] = pixel[i] }
    }
  }
  CVPixelBufferUnlockBaseAddress(frame!, [])
  frames.append(frame!, withPresentationTime: .zero)
  input.markAsFinished()
  var done = false
  writer.finishWriting { done = true }
  while !done { RunLoop.main.run(until: Date().addingTimeInterval(0.05)) }
}

/// Where the first blue and the last red stand, as parts of the width.
func ends(_ preview: [String: Any]?) -> (blue: Double, red: Double)? {
  guard let data = (preview?["picture"] as? FlutterStandardTypedData)?.data,
    let bitmap = NSBitmapImageRep(data: data)
  else { return nil }
  var found: (blue: Double, red: Double) = (2, 2)
  for x in 0..<bitmap.pixelsWide {
    for y in stride(from: 0, to: bitmap.pixelsHigh, by: 4) {
      guard let color = bitmap.colorAt(x: x, y: y)?.usingColorSpace(.deviceRGB) else { continue }
      let part = Double(x) / Double(bitmap.pixelsWide)
      if color.blueComponent > 0.7 && color.redComponent < 0.4 { found.blue = min(found.blue, part) }
      if color.redComponent > 0.7 && color.blueComponent < 0.4 { found.red = part }
    }
  }
  return found
}

// Fault: of a letter, a table and a slide only the left part was shown.
for width in [382, 960] as [CGFloat] {
  let page = preview(made("lebar\(Int(width)).pdf", slide(width)))
  let size = (page?["picture"] as? FlutterStandardTypedData).map { NSBitmapImageRep(data: $0.data)! }
  let sides = ends(page) ?? (2, 2)
  check(
    sides.blue < 0.06 && sides.red > 0.94 && sides.red < 1,
    "a page \(Int(width)) wide is shown from the first to the last of it (\(sides))")
  check(
    size != nil && abs(size!.pixelsHigh * 112 - size!.pixelsWide * 132) <= 132,
    "in the shape of a sheet")
}

/// How high the first line of letters is, as a part of the picture's width.
func letters(_ url: URL) -> Double {
  guard let data = (preview(url)?["picture"] as? FlutterStandardTypedData)?.data,
    let bitmap = NSBitmapImageRep(data: data)
  else { return 0 }
  let inked = (0..<bitmap.pixelsHigh).map { y in
    (0..<bitmap.pixelsWide / 2).contains {
      (bitmap.colorAt(x: $0, y: y)?.usingColorSpace(.deviceRGB)?.redComponent ?? 1) < 0.5
    }
  }
  let first = inked.firstIndex(of: true) ?? 0
  return Double(inked[first...].prefix { $0 }.count) / Double(bitmap.pixelsWide)
}

// Fault: a sheet of thirty columns was a grey smear.
for columns in [3, 30] {
  let rows = (1...40).map { row in
    (1...columns).map { "Warga \($0) baris \(row)" }.joined(separator: ",")
  }
  let sheet = made("kolom\(columns).csv", Data(rows.joined(separator: "\n").utf8))
  let part = letters(sheet)
  check(
    part > 1.0 / 75, "the letters of \(columns) columns are as large as on an A4 page (\(part))")
}

/// A sheet of empty cells in one pale colour, without lines between them.
func paleSheet(_ name: String, _ colour: String) -> URL {
  let base = "http://schemas.openxmlformats.org"
  let main = "xmlns=\"\(base)/spreadsheetml/2006/main\""
  let of = "\(base)/officeDocument/2006/relationships"
  let kind = "application/vnd.openxmlformats-officedocument.spreadsheetml"
  let rows = (1...30).map { row in
    "<row r=\"\(row)\">" + "ABCDEFGH".map { "<c r=\"\($0)\(row)\" s=\"1\"/>" }.joined() + "</row>"
  }
  let parts = [
    "[Content_Types].xml": """
      <Types xmlns="\(base)/package/2006/content-types">\
      <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>\
      <Default Extension="xml" ContentType="\(kind).sheet.main+xml"/>\
      <Override PartName="/sheet.xml" ContentType="\(kind).worksheet+xml"/>\
      <Override PartName="/styles.xml" ContentType="\(kind).styles+xml"/></Types>
      """,
    "_rels/.rels": """
      <Relationships xmlns="\(base)/package/2006/relationships">\
      <Relationship Id="r1" Type="\(of)/officeDocument" Target="workbook.xml"/></Relationships>
      """,
    "workbook.xml": """
      <workbook \(main) xmlns:r="\(of)"><sheets><sheet name="A" sheetId="1" r:id="r1"/></sheets></workbook>
      """,
    "_rels/workbook.xml.rels": """
      <Relationships xmlns="\(base)/package/2006/relationships">\
      <Relationship Id="r1" Type="\(of)/worksheet" Target="sheet.xml"/>\
      <Relationship Id="r2" Type="\(of)/styles" Target="styles.xml"/></Relationships>
      """,
    "styles.xml": """
      <styleSheet \(main)><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>\
      <fills count="3"><fill><patternFill patternType="none"/></fill>\
      <fill><patternFill patternType="gray125"/></fill>\
      <fill><patternFill patternType="solid"><fgColor rgb="FF\(colour)"/></patternFill></fill></fills>\
      <borders count="1"><border/></borders><cellStyleXfs count="1"><xf/></cellStyleXfs>\
      <cellXfs count="2"><xf/><xf fillId="2" applyFill="1"/></cellXfs></styleSheet>
      """,
    "sheet.xml": """
      <worksheet \(main)><sheetViews><sheetView workbookViewId="0" showGridLines="0"/></sheetViews>\
      <sheetData>\(rows.joined())</sheetData></worksheet>
      """,
  ]
  let folder = work.appendingPathComponent(name + " parts")
  for (part, words) in parts {
    let file = folder.appendingPathComponent(part)
    try! files.createDirectory(
      at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
    try! Data(("<?xml version=\"1.0\" encoding=\"UTF-8\"?>" + words).utf8).write(to: file)
  }
  let sheet = work.appendingPathComponent(name)
  let zip = Process()
  zip.executableURL = URL(fileURLWithPath: "/usr/bin/zip")
  zip.arguments = ["-qr", sheet.path, "."]
  zip.currentDirectoryURL = folder
  try! zip.run()
  zip.waitUntilExit()
  return sheet
}

// Fault: an empty form in one pale colour ended the whole app.
check(preview(paleSheet("formulir.xlsx", "DAEEF3"))?["picture"] != nil, "a pale sheet is pictured")

// Fault: of a film only the left part was left.
let moving = work.appendingPathComponent("ronda.mov")
film(moving)
let scene = ends(preview(moving)) ?? (2, 2)
check(scene.blue < 0.06 && scene.red > 0.94 && scene.red < 1, "a film keeps both its sides (\(scene))")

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

// Fault: a short sentence is the beginning of the first word of the next one.
for (first, next) in [("Ya.", "yang merah dua"), ("No.", "Not the red one.")] {
  words = Words()
  one = words.begin()
  words.heard(one, first, ended: true)
  words.heard(one, next, ended: false)
  check(words.text == "\(first) \(next)", "\"\(first)\" stays before \"\(next)\"")
}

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

// Use: a Mac set to Javanese or Sundanese first and Indonesian second. The alert
// on the disk image speaks what the app will speak.
for (languages, indonesian) in [
  (["jv-ID", "id-ID", "en-US"], true),
  (["su-ID", "id-ID"], true),
  (["id-ID", "en-US"], true),
  (["en-US", "id-ID"], false),
  (["fr-FR", "en-US"], false),
] {
  check(speaksIndonesian(languages) == indonesian, "the alert's language for \(languages)")
}

boards.forEach { $0.releaseGlobally() }
try? files.removeItem(at: work)
print(failed == 0 ? "All passed" : "\(failed) FAILED")
exit(failed == 0 ? 0 : 1)
