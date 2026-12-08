import Foundation
import XCTest
@testable import WatchCore

/// The watch's copy of the shared Actions colour table matches
/// `watch/action-roles.json` (the phone's `tile_style_tests.rs` checks the
/// same lines), and `actionTileLook` keeps the states apart: unlocked,
/// enabled and disabled differ clearly by brightness (WCAG luminance ratio
/// fill >= 1.35, border >= 2.0, text >= 2.3, the phone's thresholds),
/// disabled text stays readable (>= 4.5:1 on its fill), locked never looks
/// like disabled, and Abort stays the most prominent tile and never looks
/// disabled. Same checks as the Wear core `ActionRolesTest.kt`.
final class ActionRolesTests: XCTestCase {
    static func table() throws -> [String: Any] {
        let packageDir = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent() // WatchCoreTests
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // WatchCore
        let url = packageDir.appendingPathComponent("../../action-roles.json").standardizedFileURL
        return try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
    }

    private func hex(_ v: Any?) -> UInt32 {
        UInt32((v as? String ?? "").dropFirst(), radix: 16) ?? 0xFFFF_FFFF
    }

    private func six(_ theme: Any?) -> [UInt32] {
        let t = theme as? [String: Any] ?? [:]
        let on = t["enabled"] as? [String: Any] ?? [:]
        let off = t["disabled"] as? [String: Any] ?? [:]
        return [hex(on["fill"]), hex(on["border"]), hex(on["text"]),
                hex(off["fill"]), hex(off["border"]), hex(off["text"])]
    }

    func testTheTableMatchesTheSharedFile() throws {
        let roles = try XCTUnwrap(try Self.table()["roles"] as? [[String: Any]])
        XCTAssertEqual(roles.count, ActionRoles.all.count)
        for (json, role) in zip(roles, ActionRoles.all) {
            let key = json["role"] as? String ?? ""
            XCTAssertEqual(role.key, key)
            XCTAssertEqual(role.borderWidth, (json["border_width"] as? NSNumber)?.doubleValue, key)
            XCTAssertEqual(role.dark, six(json["dark"]), key)
            XCTAssertEqual(role.light, six(json["light"]), key)
        }
    }

    private let enabled = ActionButtonState(enabled: true, note: nil, confirm: .hold)
    private let disabled = ActionButtonState(enabled: false, note: "Fill in progress.", confirm: .hold)
    private let locked = ActionButtonState(enabled: false, note: actionsLockedNote, confirm: .hold, locked: true)

    func testEnabledAndDisabledDifferByBrightnessAndLockedIsNotDisabled() {
        for role in ActionRoles.all where role.key != ActionRoles.danger {
            let on = actionTileLook(role: role, state: enabled, active: false, badge: nil)
            let off = actionTileLook(role: role, state: disabled, active: false, badge: "Disabled")
            let held = actionTileLook(role: role, state: locked, active: false, badge: nil)
            XCTAssertGreaterThanOrEqual(actionColourContrast(on.fill, off.fill), 1.35, role.key)
            XCTAssertGreaterThanOrEqual(actionColourContrast(on.border, off.border), 2.0, role.key)
            XCTAssertGreaterThanOrEqual(actionColourContrast(on.text, off.text), 2.3, role.key)
            // Dimmed: darker on the watch's dark background.
            XCTAssertLessThan(actionColourLuminance(off.fill), actionColourLuminance(on.fill), role.key)
            XCTAssertGreaterThanOrEqual(actionColourContrast(off.text, off.fill), 4.5, role.key)
            XCTAssertGreaterThanOrEqual(actionColourContrast(on.text, on.fill), 4.5, role.key)
            // Locked: the role's enabled colours, slightly dimmed, with the lock.
            XCTAssertNotEqual(held, off, role.key)
            XCTAssertEqual(held.fill, on.fill, role.key)
            XCTAssertTrue(held.lockBadge && !off.lockBadge && !on.lockBadge, role.key)
            XCTAssertLessThan(held.opacity, 1, role.key)
            XCTAssertGreaterThanOrEqual(held.opacity, 0.75, role.key)
            XCTAssertEqual(off.badge, "Disabled")
        }
    }

    func testAbortIsTheMostProminentAndNeverLooksDisabled() {
        let abort = ActionRoles.role("danger", abort: true)
        let on = actionTileLook(role: abort, state: enabled, active: false, badge: nil)
        XCTAssertEqual(actionTileLook(role: abort, state: disabled, active: false, badge: nil), on)
        XCTAssertEqual(actionTileLook(role: abort, state: locked, active: false, badge: nil), on)
        let background: UInt32 = 0x000000
        for role in ActionRoles.all where role.key != ActionRoles.danger {
            let other = actionTileLook(role: role, state: enabled, active: false, badge: nil)
            XCTAssertGreaterThan(on.borderWidth, other.borderWidth, role.key)
            XCTAssertGreaterThan(actionColourContrast(on.fill, background),
                                 actionColourContrast(other.fill, background), role.key)
        }
    }

    func testRolesFallBackAndBrightnessFollowsTheOutputState() throws {
        XCTAssertEqual(ActionRoles.role(nil, abort: true).key, "danger")
        XCTAssertEqual(ActionRoles.role("no_such_role", abort: false).key, "neutral")
        XCTAssertEqual(ActionRoles.role("valve_dump", abort: false).key, "valve_dump")
        let dump = ActionRoles.role("valve_dump", abort: false)
        let lit = actionTileLook(role: dump, state: enabled, active: true, badge: "")
        XCTAssertTrue(lit.glow)
        XCTAssertEqual(lit.borderWidth, dump.borderWidth, "no wider border or ring")
        XCTAssertNil(lit.badge)
        // The table's dark `states` values.
        let states = try XCTUnwrap(try Self.table()["states"] as? [String: Any])
        func value(_ path: String...) -> Double? {
            var e: Any? = states
            for k in path { e = (e as? [String: Any])?[k] }
            return (e as? NSNumber)?.doubleValue
        }
        XCTAssertEqual(ActionRoles.openFillMix, value("open", "fill_mix", "dark"))
        XCTAssertEqual(ActionRoles.innerGlowAlpha, value("open", "inner_glow_alpha", "dark"))
        XCTAssertEqual(ActionRoles.bloomAlpha, value("open", "bloom_alpha", "dark"))
        XCTAssertEqual(ActionRoles.closedDim, value("closed", "dim", "dark"))
        XCTAssertEqual(ActionRoles.unknownDesaturate, value("unknown", "desaturate"))
        XCTAssertEqual(ActionRoles.disabledDesaturate, value("disabled", "desaturate"))
        for role in ActionRoles.all where role.key != ActionRoles.danger {
            let open = actionTileLook(role: role, state: enabled, active: true, badge: nil, output: "open")
            let closed = actionTileLook(role: role, state: enabled, active: false, badge: nil, output: "closed")
            let unknown = actionTileLook(role: role, state: enabled, active: false, badge: nil, output: "unknown")
            let off = actionTileLook(role: role, state: disabled, active: false, badge: nil, output: "closed")
            // Open vs closed: the fill's brightness, not the border.
            XCTAssertGreaterThanOrEqual(actionColourContrast(open.fill, closed.fill), 1.5, role.key)
            XCTAssertGreaterThan(actionColourLuminance(open.fill), actionColourLuminance(closed.fill), role.key)
            XCTAssertEqual(open.borderWidth, closed.borderWidth, role.key)
            // Unknown: never open.
            XCTAssertTrue(!unknown.glow && unknown.dashed, role.key)
            XCTAssertGreaterThanOrEqual(actionColourContrast(unknown.fill, open.fill), 1.5, role.key)
            // Disabled: dimmer still.
            XCTAssertLessThan(actionColourLuminance(off.fill), actionColourLuminance(closed.fill), role.key)
            // Open shows on a disabled button too; locked is not disabled.
            XCTAssertEqual(actionTileLook(role: role, state: disabled, active: true, badge: nil, output: "open"), open)
            let held = actionTileLook(role: role, state: locked, active: false, badge: nil, output: "closed")
            XCTAssertEqual(held.fill, closed.fill, role.key)
            XCTAssertNotEqual(held.fill, off.fill, role.key)
            // Text readable in every state (open under the inner glow's edge).
            let underText = actionMix(open.fill, open.border, ActionRoles.innerGlowAlpha * 0.1)
            XCTAssertGreaterThanOrEqual(actionColourContrast(open.text, underText), 4.5, role.key)
            for look in [closed, unknown, off] {
                XCTAssertGreaterThanOrEqual(actionColourContrast(look.text, look.fill), 4.5, role.key)
            }
        }
        // Abort never dims.
        let abort = ActionRoles.role("danger", abort: true)
        for output in [nil, "open", "closed", "unknown"] as [String?] {
            XCTAssertEqual(actionTileLook(role: abort, state: disabled, active: false, badge: nil, output: output).fill,
                           abort.dark[0])
        }
    }

    func testDecodesRoleAndStateAndOlderPayloads() throws {
        let action = try JSONDecoder().decode(PageAction.self, from: Data(#"{"cmd":"Dump","label":"Dump","role":"valve_dump"}"#.utf8))
        XCTAssertEqual(action.colourRole.key, "valve_dump")
        let old = try JSONDecoder().decode(PageAction.self, from: Data(#"{"cmd":"Abort","label":"Abort"}"#.utf8))
        XCTAssertNil(old.role)
        XCTAssertEqual(old.colourRole.key, "danger")
        let state = try JSONDecoder().decode(ActionState.self, from: Data(#"{"enabled":false,"reason":"x","active":true,"badge":"Complete"}"#.utf8))
        XCTAssertEqual(state, ActionState(enabled: false, reason: "x", active: true, badge: "Complete"))
        let plain = try JSONDecoder().decode(ActionState.self, from: Data(#"{"enabled":true}"#.utf8))
        XCTAssertEqual(plain, ActionState(enabled: true))
    }
}
