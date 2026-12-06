#if os(macOS)
import Darwin
import Foundation

/// Exact tip `--compositor-host`: fail closed into bundled `WawonaCompositorHost`
/// (Rust service with bridge listener + `libwawona`). Full Swift accessory + Metal
/// rootless path will replace this exec shim later.
private enum WawonaCompositorHostArgvBootstrap {
    static let bootstrap: Void = {
        guard CommandLine.arguments.contains("--compositor-host") else { return }
        let helper = Bundle.main.bundleURL
            .appendingPathComponent("Contents/MacOS/WawonaCompositorHost")
        guard FileManager.default.isExecutableFile(atPath: helper.path) else {
            fputs(
                "Wawona: --compositor-host requires Contents/MacOS/WawonaCompositorHost; rebuild with `cargo xtask tip macos`.\n",
                stderr
            )
            exit(1)
        }
        let tail = Array(CommandLine.arguments.dropFirst().filter { $0 != "--compositor-host" })
        let cargv: [String] = [helper.path] + tail
        cargv.withCStringArray { argv in
            execv(helper.path, argv)
        }
        fputs("Wawona: exec WawonaCompositorHost failed\n", stderr)
        exit(127)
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