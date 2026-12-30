import AppKit
import ImageIO

// Honor the orientation in the original XCTest attachment. Do not resize.
for path in CommandLine.arguments.dropFirst() {
  guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil) else { print(path); exit(1) }
  let options: [CFString: Any] = [
    kCGImageSourceCreateThumbnailFromImageAlways: true,
    kCGImageSourceCreateThumbnailWithTransform: true,
    kCGImageSourceThumbnailMaxPixelSize: 2622
  ]
  let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)!
  guard image.width == 2622 && image.height == 1206 else { print(image.width, image.height); exit(1) }
  let bitmap = NSBitmapImageRep(cgImage: image)
  // Blank column between the label and accessory at x=273 points.
  var start = 300
  var last = ""
  for y in 300...650 {
    let color = bitmap.colorAt(x: 819, y: y)!.usingColorSpace(.sRGB)!
    let rgb = [color.redComponent, color.greenComponent, color.blueComponent].map { Int(($0 * 255).rounded()) }.description
    if rgb != last {
      if y - start >= 12 { print(path, start, y, last) }
      last = rgb
      start = y
    }
  }
}
