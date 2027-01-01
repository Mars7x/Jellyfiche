// A completed clip shows an accent line between the two clocks. Check the
// centre of the bottom bar, below the movie and above the home indicator.
import AppKit
let url = URL(fileURLWithPath: CommandLine.arguments[1])
let image = NSBitmapImageRep(data: try Data(contentsOf: url))!
let w = image.pixelsWide, h = image.pixelsHigh
let visible = (h*88/100 ..< h*95/100).contains { y in
    (4...6).allSatisfy { n in
        guard let c = image.colorAt(x: w*n/10, y: y)?.usingColorSpace(.sRGB) else { return false }
        return max(c.redComponent, c.greenComponent, c.blueComponent) > 0.25
    }
}
precondition(visible, "Quick Look scrubber missing between timestamps")

// In this square-image fixture the area beneath the picture stays black.
// Check the former thumbnail row, including the selected thumbnail.
let photo = NSBitmapImageRep(data: try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[2])))!
for y in stride(from: h*87/100, to: h*94/100, by: 12) {
    for x in stride(from: w/4, to: w*3/4, by: 12) {
        guard let c = photo.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { fatalError("Bad capture") }
        precondition(max(c.redComponent, c.greenComponent, c.blueComponent) < 0.06, "Unexpected controls below photo")
    }
}
