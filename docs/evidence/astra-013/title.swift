import Foundation
import CoreGraphics
import ImageIO
let url = URL(fileURLWithPath: CommandLine.arguments[1])
let source = CGImageSourceCreateWithURL(url as CFURL, nil)!
let image = CGImageSourceCreateImageAtIndex(source, 0, nil)!
let w=image.width, h=image.height
precondition((w == 1668 && h == 2420) || (w == 2420 && h == 1668))
let ctx=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
ctx.draw(image,in:CGRect(x:0,y:0,width:w,height:h))
let p=ctx.data!.assumingMemoryBound(to:UInt8.self)
// iPad Pro 11 landscape, 2x. Sample the AX Machines title rectangle.
// XCUIScreen serializes landscape left rotated. simctl returns display orientation.
var ink = 0
for y in 287..<369 {
  for x in 32..<339 {
    let offset = 4 * (w == 1668 ? x*w + w-1-y : y*w+x)
    if max(p[offset], p[offset+1], p[offset+2]) < 96 { ink += 1 }
  }
}
print(ink)
if CommandLine.arguments.count > 2 {
  let baseline = CommandLine.arguments[2] == "missing"
  precondition(baseline ? ink == 0 : ink >= 2000, "Title ink outside expected range")
}
