import Foundation
import CoreGraphics
import ImageIO
let url = URL(fileURLWithPath: CommandLine.arguments[1])
let source = CGImageSourceCreateWithURL(url as CFURL, nil)!
let image = CGImageSourceCreateImageAtIndex(source, 0, nil)!
let w=image.width, h=image.height
precondition(w == 1206 && h == 2622)
let ctx=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
ctx.draw(image,in:CGRect(x:0,y:0,width:w,height:h))
let p=ctx.data!.assumingMemoryBound(to:UInt8.self)
// Machines large-title AX frame (16,119.7,153.3,40.7) at 3x.
// Report non-background coverage without relying on text element existence.
let base = Int(p[(360*w + 30)*4])
let ink = (360..<481).reduce(0) { sum, y in
  sum + (48..<508).filter { x in abs(Int(p[(y*w+x)*4]) - base) >= 64 }.count
}
print(url.lastPathComponent, "background red", base, "coverage", ink)
