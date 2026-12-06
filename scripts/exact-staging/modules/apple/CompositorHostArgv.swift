#if os(macOS)
import Darwin
import Foundation

/// Exact tip `--compositor-host`: in-process Swift accessory host when the executable
/// is `WawonaCompositorHost` (tip copies the main binary). Otherwise exec that helper.
/// Falls back to a Rust-only helper binary when the Swift copy is absent (UI-only builds).
private enum WawonaCompositorHostArgvBootstrap {
    private static var executableBasename: String {
        Bundle.main.executableURL?.lastPathComponent ?? ""
    }

    private static var isSwiftCompositorHostBinary: Bool {
        executableBasename == "WawonaCompositorHost"
    }

    static let bootstrap: Void = {
        if isSwiftCompositorHostBinary {
            CompositorHostInProcess.run()
            exit(0)
        }
        guard CommandLine.arguments.contains("--compositor-host") else { return }

        let helper = Bundle.main.bundleURL
            .appendingPathComponent("Contents/MacOS/WawonaCompositorHost")
        if FileManager.default.isExecutableFile(atPath: helper.path) {
            let tail = Array(CommandLine.arguments.dropFirst().filter { $0 != "--compositor-host" })
            let cargv: [String] = [helper.path] + tail
            cargv.withCStringArray { argv in
                execv(helper.path, argv)
            }
            fputs("Wawona: exec WawonaCompositorHost failed\n", stderr)
            exit(127)
        }

        fputs(
            "Wawona: --compositor-host requires Contents/MacOS/WawonaCompositorHost; rebuild with `cargo xtask tip macos`.\n",
            stderr
        )
        exit(1)
    }()
}

private let _wawonaCompositorHostArgvLink = WawonaCompositorHostArgvBootstrap.bootstrap

private extension Array where Element == String {
    func withCStringArray<R>(_ body: (UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?) -> R) -> R {
        var storage: [[CChar]] = map { Array($0.utf8CString) }
        return storage.withUnsafeMutableBufferPointer { buf in
            var ptrs = buf.map { $0.withUnsafeMutableBufferPointer { $0.baseAddress } }
            return ptrs.withUnsafeMutableBufferPointer { argv in
                body(argv.baseAddress)
            }
        }
    }
}

#endif