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

    mac = SandyMac(flutterViewController.engine.binaryMessenger)
    registerForDraggedTypes(DropDesk.types)

    super.awakeFromNib()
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
