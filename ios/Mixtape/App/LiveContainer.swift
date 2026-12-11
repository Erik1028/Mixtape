import Foundation

/// Mixtape run inside LiveContainer (how it is installed without a developer account). LiveContainer sets
/// LC_HOME_PATH for the app it runs, and keeps that app's own settings in LCAppInfo.plist inside its bundle.
///
/// Its known catch: the iOS file picker's Open button just spins for an app whose "Fix File Picker" setting is off
/// (the picker opens files for the app's own bundle id, which iOS does not know). LiveContainer applies the setting
/// when it starts the app, so it is read once, at launch, like LiveContainer does.
enum LiveContainer {
    static let isHost: Bool = ProcessInfo.processInfo.environment["LC_HOME_PATH"] != nil

    /// True when picking files or a folder would hang: inside LiveContainer with neither of its picker fixes on
    /// ("Fix File Picker", or the older "(Legacy) Fix File Picker"). Unknown (no settings file) counts as fine.
    static let pickerNeedsFix: Bool = {
        if Harness.screen == "pickerHelp" { return true }
        guard isHost else { return false }
        let url = Bundle.main.bundleURL.appendingPathComponent("LCAppInfo.plist")
        guard let info = NSDictionary(contentsOf: url) as? [String: Any] else { return false }
        func on(_ key: String) -> Bool { (info[key] as? NSNumber)?.boolValue ?? false }
        return !on("fixFilePickerNew") && !on("doSymlinkInbox")
    }()
}
