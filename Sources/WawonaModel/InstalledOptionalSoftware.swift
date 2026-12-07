import Foundation

/// Installed `wpm` wasm modules. Wawona bundles and scans for no native
/// Wayland clients or compositors; guests run those and attach remotely.
public enum InstalledOptionalSoftware {
    public struct Entry: Hashable, Sendable {
        public let id: String
        public let displayName: String
        public let executablePath: String
        public let source: Source

        public enum Source: String, Hashable, Sendable {
            case wasm
        }
    }

    /// Wasm modules already installed for `wpm` / Native Shell wasm sessions.
    public static func scanWasmModules(fileManager: FileManager = .default) -> [Entry] {
        let roots: [URL] = [
            fileManager.urls(for: .applicationSupportDirectory, in: .userDomainMask).first?
                .appendingPathComponent("Wawona/wasm", isDirectory: true),
            fileManager.urls(for: .documentDirectory, in: .userDomainMask).first?
                .appendingPathComponent("wasm", isDirectory: true),
        ].compactMap { $0 }

        var found: [Entry] = []
        var seen = Set<String>()
        for root in roots {
            guard let kids = try? fileManager.contentsOfDirectory(
                at: root,
                includingPropertiesForKeys: nil
            ) else { continue }
            for url in kids where url.pathExtension == "wasm" {
                let id = url.deletingPathExtension().lastPathComponent
                guard seen.insert(id).inserted else { continue }
                found.append(Entry(
                    id: id,
                    displayName: id,
                    executablePath: url.path,
                    source: .wasm
                ))
            }
        }
        return found.sorted { $0.id < $1.id }
    }

    public static func allInstalled(fileManager: FileManager = .default) -> [Entry] {
        scanWasmModules(fileManager: fileManager)
    }
}
