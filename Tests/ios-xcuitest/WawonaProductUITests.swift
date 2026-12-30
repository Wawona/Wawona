import CoreGraphics
import UIKit
import XCTest

final class WawonaProductUITests: XCTestCase {
    private let bundleId = "com.aspauldingcode.wawona.exact"
    private var outDir: String { ProcessInfo.processInfo.environment["WWN_RUN_DIR"] ?? "" }
    private var syncDir: String { outDir + "/sync" }

    private func waitForMarker(_ name: String, timeout: TimeInterval = 15) -> Bool {
        let path = "\(syncDir)/\(name)"
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if FileManager.default.fileExists(atPath: path) { return true }
            usleep(100_000)
        }
        return false
    }

    private func writeMarker(_ name: String, text: String = "ok") throws {
        try FileManager.default.createDirectory(atPath: syncDir, withIntermediateDirectories: true)
        try text.write(toFile: "\(syncDir)/\(name)", atomically: true, encoding: .utf8)
    }

    private func captureAndSampleCenterRGB(_ name: String) throws -> (r: Int, g: Int, b: Int) {
        let shot = XCUIScreen.main.screenshot()
        let url = URL(fileURLWithPath: "\(outDir)/\(name)")
        try shot.pngRepresentation.write(to: url)
        guard let cg = shot.image.cgImage else {
            XCTFail("Missing CGImage for \(name)")
            return (0, 0, 0)
        }
        let cx = cg.width / 2
        let cy = cg.height / 2
        var px: [UInt8] = [0, 0, 0, 0]
        let cs = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: &px, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
            space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { return (0, 0, 0) }
        ctx.draw(cg, in: CGRect(x: -cx, y: -(cg.height - 1 - cy), width: cg.width, height: cg.height))
        let rgb = (Int(px[0]), Int(px[1]), Int(px[2]))
        print("WWN_PIXEL \(name) center=(\(cx),\(cy)) rgb=\(rgb)")
        return rgb
    }

    private func expectFrame(_ name: String, _ expected: [Int]) throws {
        let deadline = ProcessInfo.processInfo.systemUptime + 5
        repeat {
            let pixel = try captureAndSampleCenterRGB(name)
            let actual = [pixel.r, pixel.g, pixel.b]
            if zip(actual, expected).allSatisfy({ abs($0.0 - $0.1) <= 2 }) { return }
        } while ProcessInfo.processInfo.systemUptime < deadline
        XCTFail("Expected \(expected) +/-2 per channel in \(name)")
    }

    func testHandshakeFullProductLifecycle() throws {
        _ = try XCTUnwrap(ProcessInfo.processInfo.environment["WWN_RUN_DIR"], "Requires scripts/run_ios_xcuitest.sh")
        continueAfterFailure = false
        XCUIDevice.shared.orientation = .portrait
        try FileManager.default.createDirectory(atPath: outDir, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(atPath: syncDir, withIntermediateDirectories: true)

        let prefix = ProcessInfo.processInfo.environment["WWN_SHOT_PREFIX"] ?? "ipad"
        let app = XCUIApplication(bundleIdentifier: bundleId)
        app.launch()

        let profile = try XCTUnwrap(ProcessInfo.processInfo.environment["WWN_PROFILE"])
        let selected = app.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] %@", profile + ",")).firstMatch
        XCTAssertTrue(selected.waitForExistence(timeout: 45))
        selected.tap()
        var startBtn = app.buttons["inspector-start"].firstMatch
        if !startBtn.waitForExistence(timeout: 6) {
            let row = app.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] %@", profile + ",")).firstMatch
            if row.waitForExistence(timeout: 8) { row.tap() }
            startBtn = app.buttons["inspector-start"].firstMatch
        }
        XCTAssertTrue(startBtn.waitForExistence(timeout: 12), "Expected inspector-start on \(prefix)")
        _ = try captureAndSampleCenterRGB("\(prefix)_1_machines.png")

        // Cycle 1: Start Bridge
        startBtn.tap()
        let surface = app.otherElements["wwn.compositor.surface"].firstMatch
        XCTAssertTrue(surface.waitForExistence(timeout: 10), "Expected wwn.compositor.surface on \(prefix)")

        // Wait for RED frame handshake
        XCTAssertTrue(waitForMarker("red_ready", timeout: 15), "Timed out waiting for red_ready")
        try expectFrame("\(prefix)_2_red.png", [235, 52, 52])
        try writeMarker("red_captured")

        // Real native touch drag (down -> motion -> up) inside active surface
        let p0 = surface.coordinate(withNormalizedOffset: CGVector(dx: 0.45, dy: 0.45))
        let p1 = surface.coordinate(withNormalizedOffset: CGVector(dx: 0.55, dy: 0.55))
        p0.press(forDuration: 0.08, thenDragTo: p1)

        // Wait for GREEN causal frame after touch
        XCTAssertTrue(waitForMarker("green_ready", timeout: 15), "Timed out waiting for green_ready")
        try expectFrame("\(prefix)_3_green_touch.png", [40, 200, 90])
        try writeMarker("green_captured")

        XCTAssertTrue(waitForMarker("letterbox_armed"))
        // The initial client buffer is 320x240. Pick the center of a real unused strip.
        let size = surface.frame.size
        let scale = min(size.width / 320, size.height / 240)
        let slackX = (size.width - 320 * scale) / 2
        let slackY = (size.height - 240 * scale) / 2
        XCTAssertGreaterThan(max(slackX, slackY), 4)
        let offset = slackX > slackY
            ? CGVector(dx: slackX / (2 * size.width), dy: 0.5)
            : CGVector(dx: 0.5, dy: slackY / (2 * size.height))
        surface.coordinate(withNormalizedOffset: offset).tap()
        try writeMarker("letterbox_tapped", text: "surface=\(size) offset=\(offset)")
        XCTAssertTrue(waitForMarker("pinch_armed"))
        surface.pinch(withScale: 1.3, velocity: 1)
        try writeMarker("pinch_done")

        // Real host rotation -> nonzero xdg_toplevel.configure -> BLUE
        XCTAssertTrue(waitForMarker("rotation_armed"))
        XCUIDevice.shared.orientation = .landscapeLeft
        try writeMarker("rotated")
        XCTAssertTrue(waitForMarker("blue_ready", timeout: 15), "Timed out waiting for blue_ready")
        try expectFrame("\(prefix)_4_blue_rotated.png", [45, 110, 245])
        try writeMarker("blue_captured")

        XCTAssertTrue(waitForMarker("full_done"))
        func stopSession() throws {
            // Restore portrait & Stop through product UI
            XCUIDevice.shared.orientation = .portrait
            let libBtn = app.buttons["client-tab-library"].firstMatch
            if libBtn.waitForExistence(timeout: 5) {
                libBtn.tap()
            } else {
                let backBtn = app.navigationBars.buttons.firstMatch
                if backBtn.exists { backBtn.tap() }
            }
            var stopBtn = app.buttons["inspector-stop"].firstMatch
            if !stopBtn.waitForExistence(timeout: 4) {
                let row = app.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] %@", profile + ",")).firstMatch
                if row.waitForExistence(timeout: 6) { row.tap() }
                stopBtn = app.buttons["inspector-stop"].firstMatch
            }
            XCTAssertTrue(stopBtn.waitForExistence(timeout: 8), "Expected inspector-stop on \(prefix)")
            stopBtn.tap()
            XCTAssertTrue(startBtn.waitForExistence(timeout: 8))
        }
        try stopSession()
        try writeMarker("stopped_1")
        XCTAssertTrue(waitForMarker("unlinked_1"))
        _ = try captureAndSampleCenterRGB("\(prefix)_5_stopped.png")

        // Cycle 2: Repeat Start Bridge and prove restarted session connects & renders PURPLE
        XCTAssertTrue(startBtn.waitForExistence(timeout: 8), "Expected inspector-start for restart on \(prefix)")
        startBtn.tap()
        XCTAssertTrue(surface.waitForExistence(timeout: 10), "Expected wwn.compositor.surface on restart")
        try writeMarker("restarted")
        XCTAssertTrue(waitForMarker("purple_ready", timeout: 15), "Timed out waiting for purple_ready on restart")
        try expectFrame("\(prefix)_6_purple_restart.png", [165, 75, 225])
        try writeMarker("purple_captured")
        XCTAssertTrue(waitForMarker("restart_done"))
        try stopSession()
        try writeMarker("stopped_2")
    }
}

#if targetEnvironment(simulator)
final class StockUIKitProbe: XCTestCase {
    @MainActor
    func testSettingsNavigation() throws {
        continueAfterFailure = false
        let settings = XCUIApplication(bundleIdentifier: "com.apple.Preferences")
        settings.activate()
        XCTAssertTrue(settings.wait(for: .runningForeground, timeout: 15))
        let general = settings.staticTexts["General"].firstMatch
        XCTAssertTrue(general.waitForExistence(timeout: 12))
        general.tap()
        XCTAssertTrue(settings.staticTexts["About"].firstMatch.waitForExistence(timeout: 10))
        let capture = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        capture.name = "Stock Settings General"
        capture.lifetime = .keepAlways
        add(capture)
    }
}
#endif

#if targetEnvironment(simulator)
final class UIKitReferenceProbe: XCTestCase {
    @MainActor
    func testSidebarSearch() {
        continueAfterFailure = false
        let lab = XCUIApplication()
        lab.launch()
        XCTAssertTrue(lab.wait(for: .runningForeground, timeout: 12))
        let search = lab.searchFields.firstMatch
        let back = lab.navigationBars.buttons["BackButton"].firstMatch
        if back.waitForExistence(timeout: 2) { back.tap() }
        XCTAssertTrue(search.waitForExistence(timeout: 10))
        let capture = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        capture.name = "UIKit sidebar"
        capture.lifetime = .keepAlways
        add(capture)
        print(lab.debugDescription)
        search.tap()
        search.typeText("Desktop")
        XCTAssertEqual(search.value as? String, "Desktop")
    }
}
#endif

#if targetEnvironment(simulator)
final class MachineLibraryProbe: XCTestCase {
    @MainActor
    func testCatalogAndAdaptiveInspector() throws {
        continueAfterFailure = false
        let remote = try XCTUnwrap(ProcessInfo.processInfo.environment["WWN_PROFILE"])
        XCTAssertFalse(remote.isEmpty)
        let device = XCUIDevice.shared
        let original = device.orientation
        defer { device.orientation = original }
        device.orientation = .portrait
        let app = XCUIApplication(bundleIdentifier: "com.aspauldingcode.wawona.exact")
        app.launch()
        func ready(_ el: XCUIElement) {
            XCTAssertTrue(el.waitForExistence(timeout: 12), el.description)
            let hit = XCTNSPredicateExpectation(
                predicate: NSPredicate(format: "hittable == true"), object: el)
            XCTAssertEqual(XCTWaiter.wait(for: [hit], timeout: 8), .completed, el.description)
        }
        func waitForLayout(landscape: Bool) {
            let axis = NSPredicate { element, _ in
                guard let frame = (element as? XCUIElement)?.frame else { return false }
                return !frame.isEmpty && (frame.width > frame.height) == landscape
            }
            let layout = XCTNSPredicateExpectation(predicate: axis, object: app.windows.firstMatch)
            XCTAssertEqual(XCTWaiter.wait(for: [layout], timeout: 12), .completed)
        }
        func capture(_ label: String) {
            let image = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
            let tree = XCTAttachment(string: app.debugDescription)
            image.name = label
            tree.name = label + "-accessibility"
            for item in [image, tree] {
                item.lifetime = .keepAlways
                add(item)
            }
        }
        let tabs = app.tabBars.firstMatch
        let machines = tabs.buttons["Machines"].firstMatch
        let settings = tabs.buttons["Settings"].firstMatch
        waitForLayout(landscape: false)
        ready(machines)
        ready(settings)
        XCTAssertTrue(machines.isSelected)
        XCTAssertFalse(app.buttons["toolbar-settings"].exists)
        let addMachine = app.buttons["machine-add"].firstMatch
        ready(addMachine)
        XCTAssertGreaterThanOrEqual(addMachine.frame.width, 44)
        XCTAssertGreaterThanOrEqual(addMachine.frame.height, 44)
        let pinned = app.buttons["scope-pinned"].firstMatch
        let all = app.buttons["scope-all"].firstMatch
        ready(pinned)
        ready(all)
        capture("machines-portrait")
        pinned.tap()
        XCTAssertTrue(pinned.isSelected)
        all.tap()
        XCTAssertTrue(all.isSelected)
        let search = app.searchFields.firstMatch
        ready(search)
        search.tap()
        search.typeText("zz-no-matching-machine-010")
        let reset = app.buttons["machines-reset"].firstMatch
        ready(reset)
        capture("machines-empty")
        reset.tap()
        ready(search)
        search.tap()
        search.typeText(remote.uppercased())
        let row = app.buttons.matching(NSPredicate(format: "label BEGINSWITH[c] %@", remote + ",")).firstMatch
        ready(row)
        capture("machines-filtered")
        row.tap()
        let edit = app.buttons["inspector-edit"].firstMatch
        ready(edit)
        capture("inspector-portrait")
        device.orientation = .landscapeLeft
        waitForLayout(landscape: true)
        ready(edit)
        if UIDevice.current.userInterfaceIdiom == .pad {
            ready(row)
            XCTAssertLessThanOrEqual(row.frame.maxX, edit.frame.minX)
        }
        capture("inspector-landscape")
        device.orientation = .portrait
        waitForLayout(landscape: false)
        ready(edit)
        ready(settings)
        settings.tap()
        XCTAssertTrue(app.buttons["settings-section-display"].waitForExistence(timeout: 10))
        capture("settings-portrait")
        machines.tap()
        ready(edit)
        if !search.isHittable {
            let back = app.navigationBars.buttons["BackButton"].firstMatch
            ready(back)
            back.tap()
        }
        ready(search)
        XCTAssertEqual((search.value as? String)?.lowercased(), remote.lowercased())
        ready(row)
        capture("machines-restored")
    }
}
#endif
