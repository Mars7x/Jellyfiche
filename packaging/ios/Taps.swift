import XCTest
import UIKit

// Drive UIKit, including the first launch with no simulator navigation flags.
final class Taps: XCTestCase {
    func testBrowseFromLaunch() throws {
        let app = XCUIApplication(bundleIdentifier: "io.github.Mars7x.Jellyfiche")
        app.launch()
        XCTAssertTrue(app.wait(for: .runningForeground, timeout: 30))
        let folder = try XCTUnwrap(ProcessInfo.processInfo.environment["PICTURES"])
        let origin = app.coordinate(withNormalizedOffset: .zero)
        let size = app.frame.size
        func tap(_ x: CGFloat, _ y: CGFloat) {
            origin.withOffset(CGVector(dx: x, dy: y)).tap()
        }
        func capture(_ name: String) throws -> Data {
            sleep(2)
            let shot = XCUIScreen.main.screenshot()
            try shot.pngRepresentation.write(to: URL(fileURLWithPath: folder)
                .appendingPathComponent("tap-\(name).png"))
            // Ignore changes to the status bar, the pressed tab and the home indicator.
            let image = try XCTUnwrap(shot.image.cgImage)
            let region = CGRect(x: 0, y: CGFloat(image.height) * 0.21,
                                width: CGFloat(image.width), height: CGFloat(image.height) * 0.41)
            let cropped = try XCTUnwrap(image.cropping(to: region.integral))
            return try XCTUnwrap(UIImage(cgImage: cropped).pngData())
        }
        let browse = try capture("browse")
        tap(size.width * 0.28, size.height - 56)
        let recent = try capture("recent")
        XCTAssertNotEqual(browse, recent, "Recent did not change the list")
        tap(size.width * 0.72, size.height - 56)
        let returned = try capture("return")
        XCTAssertNotEqual(recent, returned, "Browse did not restore locations")
        // The portrait simulator has the first location 178pt below its safe top.
        let top: CGFloat = size.height >= 852 ? 60 : 47
        tap(size.width / 2, top + 178)
        let files = try capture("files")
        XCTAssertNotEqual(returned, files, "Local folder did not open")
        tap(size.width - 36, top + 32)
        let menu = try capture("menu")
        XCTAssertNotEqual(files, menu, "Menu did not open")
        tap(24, size.height - 140)
        let dismissed = try capture("dismissed")
        XCTAssertNotEqual(menu, dismissed, "Menu stayed open")
        // With the two folders first, Clip.mp4 and Jellyfiche.png are
        // the fourth and fifth cells in this portrait grid.
        for (name, x, y) in [("photo", 0.26, 0.63), ("video", 0.74, 0.46)] {
            tap(size.width * CGFloat(x), size.height * CGFloat(y))
            let shown = try capture(name)
            XCTAssertNotEqual(dismissed, shown, "Quick Look did not open for \(name)")
            let start = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.43))
            let end = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.79))
            start.press(forDuration: 0.05, thenDragTo: end)
            let restored = try capture("\(name)-closed")
            XCTAssertEqual(restored, dismissed, "Pulling down did not restore the grid for \(name)")
        }
        for (name, y) in [("folder", 0.29), ("file", 0.63)] {
            let item = app.coordinate(withNormalizedOffset: CGVector(dx: 0.26, dy: CGFloat(y)))
            item.press(forDuration: 0.9)
            let held = try capture("held-\(name)")
            XCTAssertNotEqual(held, dismissed, "Hold did not show file actions")
            tap(size.width - 18, size.height - 130)
            let returned = try capture("released-\(name)")
            XCTAssertEqual(returned, dismissed, "Outside tap did not restore files")
        }
        XCUIDevice.shared.press(.home)
        XCTAssertTrue(app.wait(for: .runningBackground, timeout: 10) || app.state == .runningBackgroundSuspended)
        app.activate()
        XCTAssertTrue(app.wait(for: .runningForeground, timeout: 10))
        tap(size.width / 2, top + 94)
        _ = try capture("search")
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), "Search did not focus")
    }
}
