import AppKit

// Sample the empty sidebar and measure blue runs through actual control centers.
for path in CommandLine.arguments.dropFirst() {
  let data = try Data(contentsOf: URL(fileURLWithPath: path))
  let img = NSBitmapImageRep(data: data)!
  let w = img.pixelsWide
  let h = img.pixelsHigh
  precondition(w == 2622 && h == 1206)
  func rgb(_ x: Int, _ y: Int) -> [Int] {
    let c = img.colorAt(x: x, y: y)!.usingColorSpace(.sRGB)!
    return [c.redComponent, c.greenComponent, c.blueComponent].map { Int(($0 * 255).rounded()) }
  }
  print(URL(fileURLWithPath: path).lastPathComponent, w, h, "sidebar sRGB", rgb(90, 780))
  for y in [138, 336] {
    var start: Int?
    for x in 0...w {
      let c = x < w ? rgb(x, y) : [0,0,0]
      if c[2] > 200 && c[0] < 80 && c[1] < 180 {
        if start == nil { start = x }
      } else if let first = start {
        if x - first >= 15 { print("blue fill y", y, "x", first, "..<", x) }
        start = nil
      }
    }
  }
}
