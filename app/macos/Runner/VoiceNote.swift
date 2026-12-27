// Transcription of one selected attachment. No microphone, file path or network.
import AVFoundation
import AudioToolbox
import CryptoKit
import FlutterMacOS
import Speech

/// Pin the choice for a whole dictation, including pauses and new tasks.
enum SpeechRoute {
  case device, apple

  init?(local: Bool, allowApple: Bool) {
    if local { self = .device }
    else if allowApple { self = .apple }
    else { return nil }
  }

  func permits(local: Bool) -> Bool { self == .apple || local }

  static func locale(_ language: String) -> Locale? {
    switch language {
    case "en": return Locale(identifier: "en_US")
    case "id": return Locale(identifier: "id_ID")
    default: return nil
    }
  }

  /// SFSpeechRecognizer may silently fall back to the keyboard language.
  static func matches(_ actual: Locale, _ language: String) -> Bool {
    guard let expected = locale(language) else { return false }
    return actual.identifier.replacingOccurrences(of: "-", with: "_") == expected.identifier
  }
}

/// A new request cancels the previous one. Only the selected copy is read.
final class VoiceNotes {
  private var current: VoiceNote?

  func start(
    _ arguments: [String: Any], recognize: (VoiceNote) -> Void = { $0.read() },
    reply: @escaping ([String: Any]) -> Void
  ) {
    cancel()
    guard let note = VoiceNote(arguments) else { return reply(["status": "invalid"]) }
    current = note
    note.reply = { [weak self] result in
      self?.current = nil
      reply(result)
    }
    recognize(note)
  }

  func cancel() { current?.fail(.cancelled) }
}

final class VoiceNote {
  enum Problem: String, Error { case denied, invalid, unavailable, silent, tooLong, cancelled }
  private let bytes: Data
  private let language: String
  private let attachment: [String: String]
  private var recognizer: SFSpeechRecognizer?
  private var task: SFSpeechRecognitionTask?
  fileprivate var reply: (([String: Any]) -> Void)?

  init?(_ arguments: [String: Any]) {
    guard let bytes = (arguments["bytes"] as? FlutterStandardTypedData)?.data,
      (1...20 * 1024 * 1024).contains(bytes.count),
      let name = arguments["name"] as? String,
      ["wav", "m4a", "mp3", "aac", "caf", "aif", "aiff"].contains(
        (name as NSString).pathExtension.lowercased()),
      let language = arguments["language"] as? String, SpeechRoute.locale(language) != nil,
      let item = arguments["itemId"] as? String, !item.isEmpty,
      let version = arguments["version"] as? String, !version.isEmpty,
      let digest = arguments["digest"] as? String,
      digest == "sha256:" + SHA256.hash(data: bytes).map({ String(format: "%02x", $0) }).joined()
    else { return nil }
    self.bytes = bytes
    self.language = language
    attachment = ["itemId": item, "version": version, "digest": digest, "language": language]
  }

  private func finish(_ result: [String: Any]) {
    guard let reply else { return }
    self.reply = nil
    task?.cancel()
    task = nil
    recognizer = nil
    reply(result)
  }

  func fail(_ problem: Problem) { finish(["status": problem.rawValue]) }

  func heard(_ words: String) {
    guard !words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return fail(.silent) }
    guard words.utf8.count <= 16 * 1024 else { return fail(.tooLong) }
    var transcript = attachment
    transcript["text"] = words
    finish(["status": "ok", "transcript": transcript])
  }

  fileprivate func read() {
    DispatchQueue.global(qos: .userInitiated).async { [weak self] in
      guard let self else { return }
      let decoded = Result { try self.decode() }
      DispatchQueue.main.async {
        guard self.reply != nil else { return }
        switch decoded {
        case .success(let buffers): self.authorize(buffers)
        case .failure(let reason): self.fail(reason as? Problem ?? .invalid)
        }
      }
    }
  }

  private func authorize(_ buffers: [AVAudioPCMBuffer]) {
    guard let recognizer = Dictation.recognizer(for: language),
      recognizer.supportsOnDeviceRecognition else { return fail(.unavailable) }
    SFSpeechRecognizer.requestAuthorization { [weak self] status in
      DispatchQueue.main.async {
        guard let self, self.reply != nil else { return }
        guard status == .authorized else { return self.fail(.denied) }
        guard recognizer.isAvailable, recognizer.supportsOnDeviceRecognition else {
          return self.fail(.unavailable)
        }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.requiresOnDeviceRecognition = true
        request.shouldReportPartialResults = false
        self.recognizer = recognizer
        self.task = recognizer.recognitionTask(with: request) { [weak self] result, error in
          DispatchQueue.main.async {
            guard let self, self.reply != nil else { return }
            if error != nil { return self.fail(.unavailable) }
            if let result, result.isFinal { self.heard(result.bestTranscription.formattedString) }
          }
        }
        for buffer in buffers { request.append(buffer) }
        request.endAudio()
        DispatchQueue.main.asyncAfter(deadline: .now() + 75) { [weak self] in
          self?.fail(.unavailable)
        }
      }
    }
  }

  /// Decode only the bytes whose digest was checked. No URL, temporary copy
  /// or access to other files. Reject the whole note before the Speech task
  /// if it would exceed the recognizer's one-minute limit.
  func decode() throws -> [AVAudioPCMBuffer] {
    let source = Unmanaged.passRetained(bytes as NSData)
    defer { source.release() }
    var opened: AudioFileID?
    let status = AudioFileOpenWithCallbacks(
      source.toOpaque(),
      { context, offset, requested, output, count in
        let data = Unmanaged<NSData>.fromOpaque(context).takeUnretainedValue()
        guard offset >= 0, offset <= data.length else { return kAudioFilePositionError }
        let size = min(Int(requested), data.length - Int(offset))
        data.getBytes(output, range: NSRange(location: Int(offset), length: size))
        count.pointee = UInt32(size)
        return noErr
      }, nil,
      { context in Int64(Unmanaged<NSData>.fromOpaque(context).takeUnretainedValue().length) },
      nil, 0, &opened)
    guard status == noErr, let opened else { throw Problem.invalid }
    defer { AudioFileClose(opened) }
    var wrapped: ExtAudioFileRef?
    guard ExtAudioFileWrapAudioFileID(opened, false, &wrapped) == noErr,
      let file = wrapped else { throw Problem.invalid }
    defer { ExtAudioFileDispose(file) }
    var sourceFormat = AudioStreamBasicDescription()
    var size = UInt32(MemoryLayout<AudioStreamBasicDescription>.size)
    guard ExtAudioFileGetProperty(file, kExtAudioFileProperty_FileDataFormat, &size, &sourceFormat) == noErr,
      (8_000...96_000).contains(sourceFormat.mSampleRate),
      (1...2).contains(sourceFormat.mChannelsPerFrame),
      let format = AVAudioFormat(standardFormatWithSampleRate: 16_000, channels: 1),
      ExtAudioFileSetProperty(file, kExtAudioFileProperty_ClientDataFormat, size, format.streamDescription) == noErr
    else { throw Problem.invalid }
    var buffers: [AVAudioPCMBuffer] = []
    var total = 0
    while true {
      var count: UInt32 = 4096
      guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: count) else {
        throw Problem.invalid
      }
      buffer.frameLength = count
      guard ExtAudioFileRead(file, &count, buffer.mutableAudioBufferList) == noErr else {
        throw Problem.invalid
      }
      if count == 0 { break }
      total += Int(count)
      guard total <= 55 * 16_000 else { throw Problem.tooLong }
      buffer.frameLength = count
      buffers.append(buffer)
    }
    guard total > 0 else { throw Problem.invalid }
    return buffers
  }
}
