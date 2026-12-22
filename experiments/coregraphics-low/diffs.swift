import Foundation
import CoreGraphics
import ImageIO

func load(_ path: String) -> (Int, Int, [UInt8]){
    let url=URL(fileURLWithPath:path)
    let source=CGImageSourceCreateWithURL(url as CFURL,nil)!
    let im=CGImageSourceCreateImageAtIndex(source,0,nil)!
    let w=im.width,h=im.height
    var bytes=[UInt8](repeating:0,count:w*h*4)
    bytes.withUnsafeMutableBytes{ ptr in
       let ctx=CGContext(data:ptr.baseAddress,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
       ctx.draw(im,in:CGRect(x:0,y:0,width:w,height:h))
    }
    return(w,h,bytes)
}
print("frame,width,height,body_changed,footer_changed,body_nonwhite")
for i in 0..<5 {
    let (w,h,a)=load("results/old-\(i).png")
    let (ww,hh,b)=load("results/new-\(i).png")
    precondition(w==ww && h==hh)
    var changed=0,foot=0,seen=0
    for j in 0..<(w*h) {
       let n=j*4
       let footer=j/w>=h-Int(round(Double(w)*35.0/1040.0))
       if !footer && a[n]<220 {seen+=1}
       if a[n] != b[n] || a[n+1] != b[n+1] || a[n+2] != b[n+2] || a[n+3] != b[n+3] {
           if footer {foot+=1} else {changed+=1}
       }
    }
    print("\(i),\(w),\(h),\(changed),\(foot),\(seen)")
}
