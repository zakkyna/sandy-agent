import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow, NSDraggingDestination {
  private var mac: SandyMac?

  override func awakeFromNib() {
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
