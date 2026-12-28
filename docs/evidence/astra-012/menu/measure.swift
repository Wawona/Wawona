import Foundation
import CoreGraphics
import ImageIO
let url = URL(fileURLWithPath: CommandLine.arguments[1])
let source = CGImageSourceCreateWithURL(url as CFURL, nil)!
let image = CGImageSourceCreateImageAtIndex(source, 0, nil)!
let w=image.width, h=image.height
precondition(w == 1320 && h == 2868)
let ctx=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
ctx.draw(image,in:CGRect(x:0,y:0,width:w,height:h))
let p=ctx.data!.assumingMemoryBound(to:UInt8.self)
func rgb(_ x:Int,_ y:Int)->String{
 let i=(x*w+w-1-y)*4
 return String(format:"%02x%02x%02x",p[i],p[i+1],p[i+2])
}
func runs(_ limit:Int,_ sample:(Int)->String){
 var last="", start=0
 for at in 0...limit {
  let c = at==limit ? "" : sample(at)
  if c != last {
    if at-start>20 {print("\(start)..<\(at) \(last)",terminator:" ")}
    start=at;last=c
  }
 }
 print()
}
for y in [110,276,462,601,760,1150] { print("y",y);runs(h){ rgb($0,y) } }
for x in [230,495,1210,1330,2290,2460,2720] {print("x",x);runs(w){rgb(x,$0)}}
