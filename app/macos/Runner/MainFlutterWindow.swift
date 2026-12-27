import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow, NSDraggingDestination {
  private var mac: SandyMac?

  override func awakeFromNib() {
    stopOnDiskImage()
    let flutterViewController = FlutterViewController()
    let windowFrame = self.frame
    self.contentViewController = flutterViewController
    self.setFrame(windowFrame, display: true)

    RegisterGeneratedPlugins(registry: flutterViewController)

    // The Mac's own name for a folder, such as "iCloud Drive".
    FlutterMethodChannel(
      name: "sandy/files",
      binaryMessenger: flutterViewController.engine.binaryMessenger
    ).setMethodCallHandler { call, result in
      guard call.method == "displayName", let path = call.arguments as? String else {
        return result(FlutterMethodNotImplemented)
      }
      result(FileManager.default.displayName(atPath: path))
    }

    mac = SandyMac(flutterViewController.engine.binaryMessenger, flutterViewController.view)
    registerForDraggedTypes(DropDesk.types)

    super.awakeFromNib()
  }

  override func close() {
    // A scheduled job may keep Sandy running after the window closes.
    mac?.cancelSpeech()
    super.close()
  }

  /// Opened from the disk image, Sandy would keep the image from being ejected
  /// and be gone with it. It says what to do and ends before anything starts.
  private func stopOnDiskImage() {
    let volume = try? Bundle.main.bundleURL.resourceValues(forKeys: [.volumeIsReadOnlyKey])
    guard volume?.volumeIsReadOnly == true else { return }
    NSApp.mainMenu = nil
    let alert = NSAlert()
    alert.messageText =
      speaksIndonesian(Locale.preferredLanguages)
      ? "Tarik Sandy ke folder Aplikasi, lalu buka dari sana."
      : "Drag Sandy to the Applications folder, then open it there."
    NSApp.activate(ignoringOtherApps: true)
    alert.runModal()
    exit(0)
  }

  /// Does what the item's keys do. Flutter does not take the Mac's own editing
  /// commands from the menu. The item's tag is the code of its key.
  @IBAction func pressKeys(_ item: NSMenuItem) {
    // Flutter wants to know which Command and Shift are down: the left ones.
    var down = NSEvent.ModifierFlags.command.rawValue | 0x8
    if item.keyEquivalent != item.keyEquivalent.lowercased() {
      down |= NSEvent.ModifierFlags.shift.rawValue | 0x2
    }
    for (type, flags, key, code) in [
      (NSEvent.EventType.keyDown, down, item.keyEquivalent, item.tag),
      // And that they are up again.
      (.flagsChanged, 0, "", 0x37),
    ] {
      NSEvent.keyEvent(
        with: type, location: .zero, modifierFlags: NSEvent.ModifierFlags(rawValue: flags),
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: windowNumber, context: nil,
        characters: key, charactersIgnoringModifiers: key, isARepeat: false, keyCode: UInt16(code)
      ).map(sendEvent)
    }
  }

  func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
    return mac?.drops.draggingEntered(sender) ?? []
  }

  func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
    return mac?.drops.draggingUpdated(sender) ?? []
  }

  func draggingExited(_ sender: NSDraggingInfo?) {
    mac?.drops.draggingExited(sender)
  }

  func draggingEnded(_ sender: NSDraggingInfo) {
    mac?.drops.draggingEnded(sender)
  }

  func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
    return mac?.drops.performDragOperation(sender) ?? false
  }
}
