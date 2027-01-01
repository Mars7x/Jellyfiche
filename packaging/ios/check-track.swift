// A completed clip shows an accent line between the two clocks. Check the
// central part of the lower bar, away from both the filmstrip and the video.
import AppKit
let url = URL(fileURLWithPath: CommandLine.arguments[1])
let image = NSBitmapImageRep(data: try Data(contentsOf: url))!
let w = image.pixelsWide, h = image.pixelsHigh
let visible = (h*79/100 ..< h*86/100).contains { y in
    (4...6).allSatisfy { n in
        guard let c = image.colorAt(x: w*n/10, y: y)?.usingColorSpace(.sRGB) else { return false }
        return max(c.redComponent, c.greenComponent, c.blueComponent) > 0.25
    }
}
precondition(visible, "Quick Look scrubber missing between timestamps")
