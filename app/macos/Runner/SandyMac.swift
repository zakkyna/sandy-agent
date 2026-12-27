// What this Mac does for the chat box: files dropped or pasted, previews,
// dictation and pictures of the screen. The Dart side is lib/mac.dart.

import AVFoundation
import Cocoa
import FlutterMacOS
import PDFKit
import QuickLookThumbnailing
import ServiceManagement
import Speech
import UniformTypeIdentifiers
import UserNotifications

/// Whether Sandy speaks Indonesian to a person with these languages: what comes
/// before the app itself starts has to choose as the app does.
func speaksIndonesian(_ languages: [String]) -> Bool {
  Bundle.preferredLocalizations(from: ["en", "id"], forPreferences: languages).first == "id"
}

/// The private folder of the app for files that have no place of their own:
/// a pasted picture, a picture of the screen, a promised file.
final class Inbox {
  var folder: URL?

  /// A new folder of its own, so that the file in it keeps a plain name.
  func newFolder() -> URL? {
    guard let place = folder?.appendingPathComponent(UUID().uuidString) else { return nil }
    do {
      try FileManager.default.createDirectory(
        at: place, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
    } catch {
      return nil
    }
    return place
  }
}

private func plainName(_ english: String, _ indonesian: String) -> String {
  return Locale.preferredLanguages.first?.hasPrefix("id") == true ? indonesian : english
}

/// A file as Dart takes it over. Nil for a folder and whatever else is no file.
private func described(_ url: URL) -> [String: Any]? {
  // Finder can hand over a reference to a file instead of its path.
  let file = ((url as NSURL).filePathURL ?? url).resolvingSymlinksInPath()
  guard let values = try? file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
    values.isRegularFile == true
  else { return nil }
  return ["name": url.lastPathComponent, "size": values.fileSize ?? 0, "path": file.path]
}

private func fileURLs(_ board: NSPasteboard) -> [URL] {
  let found = board.readObjects(
    forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true])
  return found as? [URL] ?? []
}

/// The files of [board], else its words, else the picture on it. Words win over
/// a picture, as Word and web pages put both there.
func readClipboard(_ board: NSPasteboard, _ inbox: Inbox) -> [String: Any]? {
  let files = fileURLs(board).compactMap(described)
  if !files.isEmpty { return ["files": files] }
  let text = board.string(forType: .string)
  if text?.isEmpty != false, let picture = savedPicture(board, inbox) {
    return ["files": [picture]]
  }
  let html = board.string(forType: .html)
  if text == nil && html == nil { return nil }
  var words: [String: Any] = [:]
  words["text"] = text
  words["html"] = html
  return words
}

private func savedPicture(_ board: NSPasteboard, _ inbox: Inbox) -> [String: Any]? {
  let jpeg = NSPasteboard.PasteboardType("public.jpeg")
  guard let kind = board.availableType(from: [.png, .tiff, jpeg]),
    var data = board.data(forType: kind)
  else { return nil }
  if kind != .png {
    guard let png = NSBitmapImageRep(data: data)?.representation(using: .png, properties: [:])
    else { return nil }
    data = png
  }
  guard let file = inbox.newFolder()?.appendingPathComponent(plainName("Picture.png", "Gambar.png")),
    (try? data.write(to: file)) != nil
  else { return nil }
  return described(file)
}

/// Files held over the window and dropped on it. Text is not among the types,
/// so a drag of text never comes here.
final class DropDesk: NSObject, NSDraggingDestination {
  static let types: [NSPasteboard.PasteboardType] =
    [.fileURL]
    + NSFilePromiseReceiver.readableDraggedTypes.map { NSPasteboard.PasteboardType($0) }

  var send: ([String: Any]) -> Void = { _ in }
  private let inbox: Inbox
  private let queue = OperationQueue()
  private var held = 0

  init(_ inbox: Inbox) {
    self.inbox = inbox
  }

  private func promises(_ board: NSPasteboard) -> [NSFilePromiseReceiver] {
    // A file that is there already needs no promise, and a folder stays refused.
    if !fileURLs(board).isEmpty { return [] }
    let found = board.readObjects(forClasses: [NSFilePromiseReceiver.self], options: nil)
    return found as? [NSFilePromiseReceiver] ?? []
  }

  private func hold(_ count: Int) {
    held = count
    send(["over": count])
  }

  func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
    let board = sender.draggingPasteboard
    let count = fileURLs(board).compactMap(described).count + promises(board).count
    if count == 0 { return [] }
    hold(count)
    return .copy
  }

  func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
    return held == 0 ? [] : .copy
  }

  func draggingExited(_ sender: NSDraggingInfo?) {
    if held != 0 { hold(0) }
  }

  func draggingEnded(_ sender: NSDraggingInfo) {
    if held != 0 { hold(0) }
  }

  func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    let board = sender.draggingPasteboard
    let urls = fileURLs(board)
    let files = urls.compactMap(described)
    let promised = promises(board)
    if held != 0 { hold(0) }
    if !files.isEmpty {
      send(["files": files])
      // A folder among them, say.
      if files.count < urls.count { send(["left": urls.count - files.count]) }
      return true
    }
    // From Photos or Mail: the other app writes the file now.
    guard !promised.isEmpty, let folder = inbox.newFolder() else { return false }
    for promise in promised {
      promise.receivePromisedFiles(atDestination: folder, options: [:], operationQueue: queue) {
        [weak self] url, error in
        let file = error == nil ? described(url) : nil
        DispatchQueue.main.async {
          self?.send(file.map { ["files": [$0]] } ?? ["left": 1])
        }
      }
    }
    return true
  }
}

/// The top of [page] at the shape of a sheet: as wide as what is on the page,
/// so that only the bottom is cut. Below a page that is lower stays paper. A wide
/// [table] is cut at its right too, before its letters get smaller than those of
/// an A4 page on the same sheet: the first columns are known again, a smear is not.
private func topPart(_ page: CGImage, table: Bool) -> CGImage? {
  let width = page.width
  let height = page.height
  var pixels = [UInt8](repeating: 255, count: width * height)
  let drawn = pixels.withUnsafeMutableBytes { bytes -> Bool in
    guard
      let context = CGContext(
        data: bytes.baseAddress, width: width, height: height, bitsPerComponent: 8,
        bytesPerRow: width, space: CGColorSpaceCreateDeviceGray(),
        bitmapInfo: CGImageAlphaInfo.none.rawValue)
    else { return false }
    // Where the page is clear, it is paper.
    context.setFillColor(gray: 1, alpha: 1)
    context.fill(CGRect(x: 0, y: 0, width: width, height: height))
    context.draw(page, in: CGRect(x: 0, y: 0, width: width, height: height))
    return true
  }
  if !drawn { return page }
  var top = height
  var left = width
  var right = 0
  for y in 0..<height {
    let written = { (x: Int) in pixels[y * width + x] < 235 }
    guard let x = (0..<width).first(where: written) else { continue }
    top = min(top, y)
    left = min(left, x)
    right = max(right, (0..<width).last(where: written)!)
  }
  if top == height { return page }
  let margin = width / 40
  // Not under a third of the page, or a single word would fill the sheet.
  var wide = max(1, min(width, max(width / 3, right - left + 1 + 2 * margin)))
  if table {
    // The lines of a table are its darkest rows, and paler ones part them. On an
    // A4 page a line of letters is about a sixtieth of the width high.
    let rows = (0..<height).map { pixels[$0 * width..<($0 + 1) * width].min()! }
    let ink = (Int(rows.min()!) + 235) / 2
    let lines = rows.split { $0 >= ink }.map(\.count).sorted()
    // On a pale page nothing is dark enough for one.
    if !lines.isEmpty { wide = min(wide, 60 * lines[lines.count / 2]) }
  }
  let tall = max(1, wide * 132 / 112)
  let x = max(0, min(left - margin, width - wide))
  let y = max(0, min(top - margin, height - tall))
  guard
    let sheet = CGContext(
      data: nil, width: wide, height: tall, bitsPerComponent: 8, bytesPerRow: 0,
      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
  else { return page }
  sheet.setFillColor(gray: 1, alpha: 1)
  sheet.fill(CGRect(x: 0, y: 0, width: wide, height: tall))
  sheet.draw(page, in: CGRect(x: -x, y: tall + y - height, width: width, height: height))
  return sheet.makeImage()
}

/// The first page of the file at [path] as a PNG, and for a PDF how many pages
/// it has. Nil for what cannot be pictured. [done] is called on the main thread.
func previewFile(_ path: String, done: @escaping ([String: Any]?) -> Void) {
  let url = URL(fileURLWithPath: path)
  // The program takes no larger file either.
  guard let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
    values.isRegularFile == true, let size = values.fileSize, size > 0, size <= 20 * 1024 * 1024
  else { return done(nil) }

  var answered = false
  func answer(_ preview: [String: Any]?) {
    DispatchQueue.main.async {
      if answered { return }
      answered = true
      done(preview)
    }
  }
  // A photo and a film fill the sheet. A page of words or figures is unreadable so
  // small, so it is made larger and its top part is shown, of a wide table less
  // than its width.
  let type = UTType(filenameExtension: url.pathExtension)
  let photo = type?.conforms(to: .image) == true || type?.conforms(to: .movie) == true
  let table = type?.conforms(to: .spreadsheet) == true || type?.conforms(to: .delimitedText) == true
  let request = QLThumbnailGenerator.Request(
    fileAt: url, size: CGSize(width: 112, height: 132), scale: photo ? 2 : table ? 12 : 6,
    representationTypes: .thumbnail)
  QLThumbnailGenerator.shared.generateBestRepresentation(for: request) { picture, _ in
    guard let whole = picture?.cgImage,
      let image = photo ? whole : topPart(whole, table: table),
      let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
    else { return answer(nil) }
    var preview: [String: Any] = ["picture": FlutterStandardTypedData(bytes: png)]
    if url.pathExtension.lowercased() == "pdf", let pdf = PDFDocument(url: url), !pdf.isLocked {
      preview["pages"] = pdf.pageCount
    }
    answer(preview)
  }
  DispatchQueue.main.asyncAfter(deadline: .now() + 10) {
    if answered { return }
    QLThumbnailGenerator.shared.cancel(request)
    answer(nil)
  }
}

/// The words of one dictation. One recognition task does not last: each has a
/// piece of its own, and no piece is ever taken back.
struct Words {
  private struct Piece {
    /// Sentences the recognizer finished and may not repeat, and what it hears.
    var kept = ""
    var live = ""
    var closed = false
    var done = false
  }
  private var pieces: [Piece] = []

  private static func join(_ words: [String]) -> String {
    return words.filter { !$0.isEmpty }.joined(separator: " ")
  }

  mutating func begin() -> Int {
    pieces.append(Piece())
    return pieces.count - 1
  }

  /// The words alone: a sentence written anew with a capital or a comma is still
  /// the same sentence.
  private static func bare(_ words: String) -> [String] {
    return words.lowercased().split { !$0.isLetter && !$0.isNumber }.map(String.init)
  }

  /// [ended] says a sentence is finished. After a pause the recognizer may start
  /// over with the next one, leaving out what was said before.
  mutating func heard(_ piece: Int, _ text: String, ended: Bool) {
    guard pieces.indices.contains(piece), !pieces[piece].done else { return }
    // An empty result takes nothing away.
    if !text.isEmpty {
      if pieces[piece].closed && !Words.bare(text).starts(with: Words.bare(pieces[piece].live)) {
        pieces[piece].kept = Words.join([pieces[piece].kept, pieces[piece].live])
      }
      pieces[piece].live = text
      pieces[piece].closed = ended
    } else if ended {
      pieces[piece].closed = true
    }
  }

  mutating func end(_ piece: Int) {
    pieces[piece].done = true
  }

  var text: String {
    return Words.join(pieces.flatMap { [$0.kept, $0.live] })
  }

  /// How much of [text] will not change, in UTF-16 as Dart counts.
  var settled: Int {
    var sure: [String] = []
    for piece in pieces {
      sure.append(piece.kept)
      if piece.done || piece.closed { sure.append(piece.live) }
      if !piece.done { break }
    }
    return Words.join(sure).utf16.count
  }
}

/// Turns speech into words with Apple's recognizer. Nothing is written to disk.
final class Dictation {
  private enum Mode { case idle, asking, listening, paused, finishing }

  var onState: (String, String, Int, Bool) -> Void = { _, _, _, _ in }
  var onLevel: (Double) -> Void = { _ in }

  private var mode = Mode.idle
  /// Raised when a dictation is over, so that late answers change nothing.
  private var session = 0
  private var recognizer: SFSpeechRecognizer?
  private var route: SpeechRoute?
  private var engine: AVAudioEngine?
  private var microphone = 0
  private var changes: NSObjectProtocol?
  private var words = Words()
  private var tasks: [Int: SFSpeechRecognitionTask] = [:]
  private var piece = 0
  private var began = Date()
  private var failures = 0
  private var request: SFSpeechAudioBufferRecognitionRequest?
  /// The microphone's thread adds to [request].
  private let lock = NSLock()

  static func recognizer(for language: String) -> SFSpeechRecognizer? {
    guard let locale = SpeechRoute.locale(language),
      let selected = SFSpeechRecognizer(locale: locale),
      SpeechRoute.matches(selected.locale, language)
    else { return nil }
    return selected
  }

  /// Who gets the voice. Nil when it stays on this Mac.
  static func listener(for language: String) -> String? {
    guard let selected = recognizer(for: language) else { return nil }
    return selected.supportsOnDeviceRecognition ? nil : "Apple"
  }

  /// A request without the person's explicit choice stays on this Mac.
  func start(_ language: String, allowApple: Bool = false) {
    stop()
    words = Words()
    failures = 0
    mode = .asking
    guard let selected = Dictation.recognizer(for: language),
      let route = SpeechRoute(local: selected.supportsOnDeviceRecognition, allowApple: allowApple)
    else { return giveUp() }
    self.route = route
    recognizer = selected
    let session = self.session
    SFSpeechRecognizer.requestAuthorization { status in
      DispatchQueue.main.async {
        guard session == self.session else { return }
        if status != .authorized { return self.close("denied") }
        AVCaptureDevice.requestAccess(for: .audio) { allowed in
          DispatchQueue.main.async {
            guard session == self.session else { return }
            if !allowed { return self.close("denied") }
            self.listen()
          }
        }
      }
    }
  }

  func pause() {
    guard mode == .listening else { return }
    mode = .paused
    closeMicrophone()
    tell()
  }

  func resume() {
    if mode == .paused { listen() }
  }

  func finish() {
    if mode == .asking { return cancel() }
    guard mode == .listening || mode == .paused else { return }
    mode = .finishing
    closeMicrophone()
    if tasks.isEmpty { return close("finished") }
    // The last words are still on their way.
    let session = self.session
    DispatchQueue.main.asyncAfter(deadline: .now() + 3) {
      if session == self.session { self.close("finished") }
    }
  }

  func cancel() {
    if mode != .idle { close("cancelled") }
  }

  private func stop() {
    session += 1
    mode = .idle
    closeMicrophone()
    tasks.values.forEach { $0.cancel() }
    tasks = [:]
    recognizer = nil
    route = nil
  }

  private func close(_ phase: String, failed: Bool = false) {
    stop()
    let text = phase == "cancelled" ? "" : words.text
    words = Words()
    onState(phase, text, text.utf16.count, failed)
  }

  /// What can be done when listening is not possible: keep what was heard, and
  /// say so where that is nothing.
  private func giveUp() {
    close("finished", failed: true)
  }

  private func tell() {
    onState(mode == .paused ? "paused" : "recording", words.text, words.settled, false)
  }

  private func listen() {
    guard canListen else { return giveUp() }
    let engine = AVAudioEngine()
    let input = engine.inputNode
    let format = input.outputFormat(forBus: 0)
    // No microphone.
    guard format.sampleRate > 0, format.channelCount > 0 else { return giveUp() }
    mode = .listening
    guard newTask() else { return giveUp() }
    let session = self.session
    let microphone = self.microphone
    input.installTap(onBus: 0, bufferSize: 4096, format: format) { [weak self] buffer, _ in
      guard let self = self else { return }
      self.lock.lock()
      if self.microphone == microphone { self.request?.append(buffer) }
      self.lock.unlock()
      let level = Dictation.level(buffer)
      DispatchQueue.main.async {
        if session == self.session && self.microphone == microphone { self.hear(level) }
      }
    }
    self.engine = engine
    // Headphones in or out: the microphone is opened anew.
    changes = NotificationCenter.default.addObserver(
      forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main
    ) { [weak self] _ in
      guard let self = self, self.mode == .listening, self.microphone == microphone else { return }
      self.closeMicrophone()
      self.listen()
    }
    do {
      try engine.start()
    } catch {
      return giveUp()
    }
    tell()
  }

  private static func level(_ buffer: AVAudioPCMBuffer) -> Double {
    guard let samples = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return 0 }
    var sum: Float = 0
    for i in 0..<Int(buffer.frameLength) { sum += samples[i] * samples[i] }
    let decibels = 20 * log10(Double((sum / Float(buffer.frameLength)).squareRoot()) + 1e-7)
    return min(1, max(0, (decibels + 50) / 50))
  }

  private func hear(_ level: Double) {
    guard mode == .listening else { return }
    onLevel(level)
    // A task has a time limit. The next one starts before that, in a quiet
    // moment when there is one, and the old one still delivers its words.
    let age = Date().timeIntervalSince(began)
    if age > 55 || (age > 45 && level < 0.2) {
      let old = request
      guard newTask() else { return giveUp() }
      old?.endAudio()
    }
  }

  private var canListen: Bool {
    guard let recognizer, let route else { return false }
    return recognizer.isAvailable && route.permits(local: recognizer.supportsOnDeviceRecognition)
      && SFSpeechRecognizer.authorizationStatus() == .authorized
      && AVCaptureDevice.authorizationStatus(for: .audio) == .authorized
  }

  private func newTask() -> Bool {
    guard canListen, let recognizer, let route else { return false }
    let request = SFSpeechAudioBufferRecognitionRequest()
    request.shouldReportPartialResults = true
    request.requiresOnDeviceRecognition = route == .device
    if #available(macOS 13, *) { request.addsPunctuation = true }
    lock.lock()
    self.request = request
    lock.unlock()
    let piece = words.begin()
    self.piece = piece
    began = Date()
    let session = self.session
    tasks[piece] = recognizer.recognitionTask(with: request) { [weak self] result, error in
      DispatchQueue.main.async {
        guard let self = self, session == self.session, self.tasks[piece] != nil else { return }
        if let result = result {
          self.words.heard(
            piece, result.bestTranscription.formattedString,
            ended: result.isFinal || result.speechRecognitionMetadata != nil)
          self.failures = 0
        }
        if result?.isFinal == true || error != nil {
          self.ended(piece, failed: error != nil)
        } else {
          self.tell()
        }
      }
    }
    return true
  }

  /// A task is over: after a pause, at its time limit, or because it cannot run.
  private func ended(_ piece: Int, failed: Bool) {
    tasks[piece] = nil
    words.end(piece)
    if mode == .finishing {
      if tasks.isEmpty { close("finished") }
      return
    }
    if mode == .listening && piece == self.piece {
      // One that fails at once, again and again, will not start working.
      if failed && Date().timeIntervalSince(began) < 1 { failures += 1 }
      if failures >= 3 { return giveUp() }
      guard newTask() else { return giveUp() }
    }
    tell()
  }

  private func closeMicrophone() {
    if let changes = changes { NotificationCenter.default.removeObserver(changes) }
    changes = nil
    engine?.inputNode.removeTap(onBus: 0)
    engine?.stop()
    engine = nil
    lock.lock()
    microphone += 1
    request?.endAudio()
    request = nil
    lock.unlock()
  }
}

/// One stream of events to Dart.
private final class Events: NSObject, FlutterStreamHandler {
  var sink: FlutterEventSink?
  var stopped: (() -> Void)?

  init(_ name: String, _ messenger: FlutterBinaryMessenger) {
    super.init()
    FlutterEventChannel(name: name, binaryMessenger: messenger).setStreamHandler(self)
  }

  func onListen(withArguments arguments: Any?, eventSink: @escaping FlutterEventSink) -> FlutterError? {
    sink = eventSink
    return nil
  }

  func onCancel(withArguments arguments: Any?) -> FlutterError? {
    sink = nil
    stopped?()
    return nil
  }
}

/// The channels of lib/mac.dart.
final class SandyMac {
  /// Something is still to come by the clock: Sandy runs on without its window.
  static var stays = false
  let drops: DropDesk
  private let inbox = Inbox()
  private let dictation = Dictation()
  private let voiceNotes = VoiceNotes()
  private let dropped: Events
  private let captured: Events
  private var screen: Process?
  private var sharing: NSSharingServicePicker?
  /// What Flutter draws on.
  private weak var view: NSView?

  init(_ messenger: FlutterBinaryMessenger, _ view: NSView) {
    self.view = view
    drops = DropDesk(inbox)
    dropped = Events("sandy/drops", messenger)
    captured = Events("sandy/capture", messenger)
    captured.stopped = { [weak self] in self?.dictation.cancel() }
    drops.send = { [dropped] news in dropped.sink?(news) }
    dictation.onState = { [captured] phase, transcript, settled, failed in
      captured.sink?([
        "kind": "dictation", "phase": phase, "transcript": transcript, "settled": settled,
        "failed": failed,
      ])
    }
    dictation.onLevel = { [captured] level in captured.sink?(["level": level]) }
    FlutterMethodChannel(name: "sandy/mac", binaryMessenger: messenger)
      .setMethodCallHandler { [weak self] call, result in self?.handle(call, result) }
  }

  func cancelSpeech() {
    dictation.cancel()
    voiceNotes.cancel()
  }

  private func handle(_ call: FlutterMethodCall, _ result: @escaping FlutterResult) {
    let text = call.arguments as? String ?? ""
    switch call.method {
    case "share":
      guard let asked = call.arguments as? [String: Any], let at = asked["at"] as? [Double],
            let view else { break }
      let path = asked["path"] as? String
      sharing = NSSharingServicePicker(
        items: [path.map { URL(fileURLWithPath: $0) } ?? asked["text"] ?? ""])
      let top = view.isFlipped ? at[1] : view.bounds.height - at[1] - at[3]
      let button = NSRect(x: at[0], y: top, width: at[2], height: at[3])
      sharing?.show(relativeTo: button, of: view, preferredEdge: .minY)
    case "stay":
      Self.stays = call.arguments as? Bool ?? false
      // The window was closed while a schedule was on, and now none is. The news
      // of this moment gets the time to reach the Mac.
      DispatchQueue.main.asyncAfter(deadline: .now() + 2) {
        let window = NSApp.windows.contains { $0.isVisible || $0.isMiniaturized }
        if !Self.stays && !NSApp.isHidden && !window { NSApp.terminate(nil) }
      }
    case "askNews":
      UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { _, _ in }
    case "news":
      guard let words = call.arguments as? [String: String] else { break }
      let news = UNMutableNotificationContent()
      news.title = words["title"] ?? ""
      news.body = words["text"] ?? ""
      news.sound = .default
      // Without the person's yes the Mac shows nothing.
      UNUserNotificationCenter.current().add(
        UNNotificationRequest(identifier: UUID().uuidString, content: news, trigger: nil))
    case "opensAtStart":
      return result(SMAppService.mainApp.status == .enabled)
    case "openAtStart":
      let app = SMAppService.mainApp
      if call.arguments as? Bool == true {
        try? app.register()
        // The person turned it off in the Mac's settings, and only there it
        // goes on again.
        if app.status == .requiresApproval { SMAppService.openSystemSettingsLoginItems() }
      } else {
        try? app.unregister()
      }
      return result(app.status == .enabled)
    case "inbox":
      inbox.folder = URL(fileURLWithPath: text, isDirectory: true)
    case "clipboard":
      return result(readClipboard(.general, inbox))
    case "preview":
      return previewFile(text) { result($0) }
    case "listener":
      return result(Dictation.listener(for: text))
    case "dictate":
      screen?.terminate()
      let choice = call.arguments as? [String: Any]
      dictation.start(choice?["language"] as? String ?? text,
                      allowApple: choice?["allowApple"] as? Bool == true)
    case "transcribe":
      guard let choice = call.arguments as? [String: Any] else {
        return result(["status": "invalid"])
      }
      return voiceNotes.start(choice) { result($0) }
    case "cancelTranscription":
      voiceNotes.cancel()
    case "screen":
      dictation.cancel()
      takeScreen()
    case "pause":
      dictation.pause()
    case "resume":
      dictation.resume()
    case "finish":
      dictation.finish()
    case "cancel":
      dictation.cancel()
      screen?.terminate()
    default:
      return result(FlutterMethodNotImplemented)
    }
    result(nil)
  }

  private func tellScreen(_ phase: String, _ files: [[String: Any]] = []) {
    captured.sink?(["kind": "screen", "phase": phase, "files": files])
  }

  /// One picture of a part of the screen, chosen with the mouse.
  private func takeScreen() {
    if screen != nil { return }
    // Asks macOS the first time.
    guard CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() else {
      return tellScreen("denied")
    }
    let name = plainName("Screenshot.png", "Tangkapan layar.png")
    guard let file = inbox.newFolder()?.appendingPathComponent(name) else {
      return tellScreen("cancelled")
    }
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    process.arguments = ["-i", "-x", file.path]
    process.terminationHandler = { [weak self] _ in
      DispatchQueue.main.async {
        self?.screen = nil
        // Escape leaves no file.
        if let picture = described(file) {
          self?.tellScreen("finished", [picture])
        } else {
          self?.tellScreen("cancelled")
        }
      }
    }
    do {
      try process.run()
    } catch {
      return tellScreen("cancelled")
    }
    screen = process
    tellScreen("recording")
  }
}
