// Offline audit of simulator screenshots. Live causality requires XCUITest.
import Foundation
import ImageIO

struct AuditFailure: Error, CustomStringConvertible {
    let description: String
    init(_ message: String) { description = message }
}

let frames = [
    ("2_red", [235, 52, 52]),
    ("3_green_touch", [40, 200, 90]),
    ("4_blue_rotated", [45, 110, 245]),
    ("6_purple_restart", [165, 75, 225]),
]
do {
    guard CommandLine.arguments.count == 3 else {
        throw AuditFailure("usage: VerifyFrames.swift DIRECTORY iphone|ipad")
    }
    let directory = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
    let prefix = CommandLine.arguments[2]
    for (label, expected) in frames {
        let url = directory.appendingPathComponent("\(prefix)_\(label).png")
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
              let ctx = CGContext(data: nil, width: 1, height: 1, bitsPerComponent: 8,
                                  bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB(),
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue),
              let data = ctx.data else {
            throw AuditFailure("Cannot decode \(url.lastPathComponent)")
        }
        let x = image.width / 2
        let y = image.height / 2
        ctx.draw(image, in: CGRect(x: -x, y: -(image.height - 1 - y),
                                   width: image.width, height: image.height))
        let actual = (0..<3).map { Int(data.load(fromByteOffset: $0, as: UInt8.self)) }
        print(url.lastPathComponent, x, y, actual)
        guard zip(actual, expected).allSatisfy({ abs($0.0 - $0.1) <= 2 }) else {
            throw AuditFailure("Expected \(expected) +/-2, got \(actual)")
        }
    }
} catch {
    FileHandle.standardError.write(Data("\(error)\n".utf8))
    exit(1)
}
