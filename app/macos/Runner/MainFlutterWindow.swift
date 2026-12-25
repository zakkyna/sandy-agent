import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow {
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

    super.awakeFromNib()
  }
}
