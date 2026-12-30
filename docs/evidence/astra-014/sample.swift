import Foundation
import CoreGraphics
import ImageIO
let url = URL(fileURLWithPath: CommandLine.arguments[1])
let source = CGImageSourceCreateWithURL(url as CFURL, nil)!
let image = CGImageSourceCreateImageAtIndex(source, 0, nil)!
let w=image.width, h=image.height
let ctx=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
ctx.draw(image,in:CGRect(x:0,y:0,width:w,height:h))
let p=ctx.data!.assumingMemoryBound(to:UInt8.self)
// Inputs are UIKit points. Match the original XCUIScreen orientation.
let a = CommandLine.arguments.dropFirst(2).map { Double($0)! }
let scale = Int(a[0])
let wide = a[1] == 1
var counts: [UInt32: Int] = [:]
for y in Int(a[3]*Double(scale))..<Int((a[3]+a[5])*Double(scale)) {
  for x in Int(a[2]*Double(scale))..<Int((a[2]+a[4])*Double(scale)) {
    let (i,j) = wide ? (w-1-y,x) : (x,y)
    guard i >= 0 && i < w && j >= 0 && j < h else {continue}
    let offset = (j*w+i)*4
    let r = p[offset], g = p[offset+1], b = p[offset+2]
    if max(r,g,b) - min(r,g,b) >= 70 {
      counts[UInt32(r)<<16 | UInt32(g)<<8 | UInt32(b), default:0] += 1
    }
  }
}
if let result = counts.max(by: {$0.value < $1.value}) {
  print(String(format:"%06x",result.key), result.value)
} else {print("none 0")}
