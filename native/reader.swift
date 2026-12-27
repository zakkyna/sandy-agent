// Sandy's eyes: what macOS can already read. It reads the one file named and
// writes one JSON object to standard output. sandy-host runs it confined.
//
// usage: sandy-reader pdf|text|picture|thumbnail|size|film <file> | sandy-reader look|page <file> <page>
import AVFoundation
import AppKit
import ImageIO
import PDFKit
import Vision

// Pages without a text layer that are read from their picture, for one file.
let scannedPages = 20
let longSide: CGFloat = 1400

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

// Nil when macOS could not recognise, which is not the same as seeing no text.
// It is tried twice: a busy Mac can fail once.
func words(in image: CGImage) -> String? {
    var failed = ""
    for _ in 1...2 {
        let request = VNRecognizeTextRequest()
        if #available(macOS 13.0, *) { request.automaticallyDetectsLanguage = true }
        do {
            try VNImageRequestHandler(cgImage: image).perform([request])
            return (request.results ?? [])
                .compactMap { $0.topCandidates(1).first?.string }
                .joined(separator: "\n")
        } catch { failed = "\(error)" }
    }
    FileHandle.standardError.write(Data("no text recognition: \(failed)\n".utf8))
    return nil
}

// Text as JSON can carry it: half a character becomes the mark for one that cannot
// be read.
func sound(_ text: String) -> String { String(decoding: text.utf16, as: UTF16.self) }

// What was recognised in a picture, or the mark that nothing could be. Where
// macOS is refused a part it needs, it finds nothing and calls that a success. So
// an empty answer counts only when a word drawn here is found the same way.
func recognised(_ image: CGImage) -> [String: Any] {
    guard let text = words(in: image), !text.isEmpty || !(words(in: sample()) ?? "").isEmpty
    else { return ["text": "", "unreadable": true] }
    return ["text": text]
}

func sample() -> CGImage {
    let context = sheet(CGSize(width: 240, height: 80), scale: 1)
    let font = CTFontCreateWithName("Helvetica" as CFString, 36, nil)
    let word = NSAttributedString(
        string: "Sandy",
        attributes: [NSAttributedString.Key(kCTFontAttributeName as String): font])
    context.textPosition = CGPoint(x: 40, y: 24)
    CTLineDraw(CTLineCreateWithAttributedString(word), context)
    return context.makeImage()!
}

func jpeg(_ image: CGImage) -> String {
    let bitmap = NSBitmapImageRep(cgImage: image)
    guard let data = bitmap.representation(using: .jpeg, properties: [.compressionFactor: 0.7])
    else { fail("no picture could be made") }
    return data.base64EncodedString()
}

// An empty white sheet to draw on, `size` points across.
func sheet(_ size: CGSize, scale: CGFloat) -> CGContext {
    guard let context = CGContext(
        data: nil, width: max(1, Int(size.width * scale)), height: max(1, Int(size.height * scale)),
        bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
    else { fail("no picture could be made") }
    context.setFillColor(CGColor(red: 1, green: 1, blue: 1, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: context.width, height: context.height))
    context.scaleBy(x: scale, y: scale)
    return context
}

func picture(of page: PDFPage) -> CGImage {
    var size = page.bounds(for: .cropBox).size
    if page.rotation % 180 != 0 { size = CGSize(width: size.height, height: size.width) }
    let longest = max(size.width, size.height)
    if !(longest > 0) { fail("the page has no size") }
    let context = sheet(size, scale: longSide / longest)
    page.draw(with: .cropBox, to: context)
    return context.makeImage()!
}

func document(_ url: URL) -> PDFDocument {
    guard let document = PDFDocument(url: url), !document.isLocked, document.pageCount > 0
    else { fail("not a PDF that can be read, or locked by a password") }
    return document
}

// Word processor files, as AppKit reads them.
func written(_ url: URL) -> NSAttributedString {
    let types: [String: NSAttributedString.DocumentType] = [
        "doc": .docFormat, "docx": .officeOpenXML, "rtf": .rtf, "odt": .openDocument,
    ]
    guard let type = types[url.pathExtension.lowercased()] else { fail("not a text document") }
    do {
        return try NSAttributedString(url: url, options: [.documentType: type], documentAttributes: nil)
    } catch { fail("this document cannot be read: \(error.localizedDescription)") }
}

// Page `number` of a text document laid out on A4, and how many pages it takes.
func layout(_ url: URL, page number: Int) -> (CGImage, Int) {
    let paper = CGSize(width: 595, height: 842)
    let margin: CGFloat = 56
    let storage = NSTextStorage(attributedString: written(url))
    let manager = NSLayoutManager()
    storage.addLayoutManager(manager)
    var pages: [NSTextContainer] = []
    var laid = 0
    repeat {
        let page = NSTextContainer(
            size: CGSize(width: paper.width - 2 * margin, height: paper.height - 2 * margin))
        manager.addTextContainer(page)
        pages.append(page)
        let range = manager.glyphRange(for: page)
        if range.length == 0 { break }
        laid = NSMaxRange(range)
    } while laid < manager.numberOfGlyphs && pages.count < 500
    let page = pages[min(max(number, 1), pages.count) - 1]
    let context = sheet(paper, scale: longSide / paper.height)
    context.translateBy(x: 0, y: paper.height)
    context.scaleBy(x: 1, y: -1)
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: true)
    let range = manager.glyphRange(for: page)
    let origin = CGPoint(x: margin, y: margin)
    manager.drawBackground(forGlyphRange: range, at: origin)
    manager.drawGlyphs(forGlyphRange: range, at: origin)
    return (context.makeImage()!, pages.count)
}

// Opening a PDF or laying out a page makes AppKit ask macOS to take the process
// in as an app. The reader is refused inside its confinement, and macOS can end a
// refused program without a word. A process that says it is a daemon never asks.
// The call is not in the public headers, so it is looked up: without it the
// reader works as it did before.
typealias SetDaemon = @convention(c) (UInt8) -> Int32
if let found = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "SetApplicationIsDaemon") {
    _ = unsafeBitCast(found, to: SetDaemon.self)(1)
}

let arguments = CommandLine.arguments
if arguments.count < 3 { fail("usage: sandy-reader pdf|text|picture|thumbnail|size|film|look|page <file> [page]") }
let url = URL(fileURLWithPath: arguments[2])
let answer: [String: Any]
switch arguments[1] {
case "pdf":
    let pdf = document(url)
    var scanned = 0
    let pages: [[String: Any]] = (0..<pdf.pageCount).map { index in
        let page = pdf.page(at: index)!
        let text = sound(page.string ?? "")
        if !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            // PDFKit takes the upright lines of a table for the edges of columns of text.
            // What goes back up the page may then be a table, column by column.
            let lines = (page.selection(for: page.bounds(for: .mediaBox))?.selectionsByLine() ?? []).map { $0.bounds(for: page) }
            return ["text": text, "seen": false, "columns": zip(lines, lines.dropFirst()).contains { $0.maxY < $1.midY }]
        }
        if scanned >= scannedPages { return ["text": "", "seen": false, "skipped": true] }
        scanned += 1
        var read = autoreleasepool { recognised(picture(of: page)) }
        read["seen"] = true
        return read
    }
    let size = pdf.page(at: 0)!.bounds(for: .cropBox).size
    // A file can say a size that is no number of points.
    let points = [size.width, size.height].map { Int(exactly: $0.rounded(.down)) ?? 0 }
    answer = ["pages": pages, "width": points[0], "height": points[1]]
case "page":
    // One page of a PDF for the person, whatever the file is called.
    let pdf = document(url)
    let number = arguments.count > 3 ? Int(arguments[3]) ?? 1 : 1
    if number < 1 || number > pdf.pageCount { fail("there is no such page") }
    let bitmap = NSBitmapImageRep(cgImage: picture(of: pdf.page(at: number - 1)!))
    guard let data = bitmap.representation(using: .png, properties: [:])
    else { fail("no picture could be made") }
    answer = ["pages": pdf.pageCount, "picture": data.base64EncodedString()]
case "text":
    answer = ["text": sound(written(url).string)]
case "picture", "thumbnail", "size":
    // As a viewer shows it: turned the way the camera held it. "size" still
    // decodes a small one, to know that the file opens.
    let whole = arguments[1] != "size"
    guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
        let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
        var width = properties[kCGImagePropertyPixelWidth] as? Int,
        var height = properties[kCGImagePropertyPixelHeight] as? Int,
        let image = CGImageSourceCreateThumbnailAtIndex(
            source, 0,
            [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: whole ? Int(longSide) : 64,
            ] as CFDictionary)
    else { fail("not a picture that can be read") }
    let tag = properties[kCGImagePropertyOrientation] as? Int ?? 1
    let stored = "\(width) x \(height)"
    if tag > 4 { swap(&width, &height) }
    if !whole {
        answer = ["width": width, "height": height]
        break
    }
    // On white, so that what is see-through does not turn black.
    let size = CGSize(width: image.width, height: image.height)
    let context = sheet(size, scale: 1)
    context.draw(image, in: CGRect(origin: .zero, size: size))
    let flat = context.makeImage()!
    let text = arguments[1] == "picture" ? recognised(flat) : [:]
    answer = text.merging(
        [
            "width": width, "height": height, "picture": jpeg(flat),
            "stored": tag > 1 ? stored : "",
        ]) { _, new in new }
case "film":
    // It goes through every stored picture without drawing it: a film that was cut
    // off can still name all of them at its start.
    let film = AVURLAsset(url: url)
    guard film.isPlayable, let track = film.tracks(withMediaType: .video).first,
        let reader = try? AVAssetReader(asset: film)
    else { fail("no film that plays") }
    let pictures = AVAssetReaderTrackOutput(track: track, outputSettings: nil)
    reader.add(pictures)
    var count = 0
    if reader.startReading() {
        while let next = pictures.copyNextSampleBuffer() { count += CMSampleBufferGetNumSamples(next) }
    }
    if count == 0 || reader.status != .completed { fail("it is cut off") }
    answer = ["pictures": count]
case "look":
    let number = arguments.count > 3 ? Int(arguments[3]) ?? 1 : 1
    if url.pathExtension.lowercased() == "pdf" {
        let pdf = document(url)
        let index = min(max(number, 1), pdf.pageCount) - 1
        let image = picture(of: pdf.page(at: index)!)
        answer = ["page": index + 1, "pages": pdf.pageCount, "picture": jpeg(image)]
    } else {
        let (image, count) = layout(url, page: number)
        answer = ["page": min(max(number, 1), count), "pages": count, "picture": jpeg(image)]
    }
default:
    fail("unknown command")
}
FileHandle.standardOutput.write(try! JSONSerialization.data(withJSONObject: answer))
