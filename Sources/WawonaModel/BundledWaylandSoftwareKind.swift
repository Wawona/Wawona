import Foundation

/// Catalog group for Wayland launchers in the machine editor picker.
/// Wawona bundles no Wayland clients or compositors; guests run them and
/// attach over the bridge. Custom commands belong under Native Shell →
/// Terminal, not in this catalog.
public enum BundledWaylandSoftwareKind: Int, CaseIterable, Codable, Sendable, Comparable {
    case other = 0

    public static func < (lhs: BundledWaylandSoftwareKind, rhs: BundledWaylandSoftwareKind) -> Bool {
        lhs.rawValue < rhs.rawValue
    }

    /// Section header in the Native Shell → Wayland client picker.
    public var sectionTitle: String {
        switch self {
        case .other: return "Wayland"
        }
    }

    /// Launcher ids are not classified by name.
    public static func kind(forClientId id: String) -> BundledWaylandSoftwareKind {
        .other
    }
}

public extension Array where Element == ClientLauncher {
    /// Wayland picker groups. Drops shell/wasm session entries.
    func waylandPickerGrouped() -> [(kind: BundledWaylandSoftwareKind, clients: [ClientLauncher])] {
        let visible = filter {
            $0.name != "wawona-shell" && $0.name != "wawona-wasm"
        }
        return BundledWaylandSoftwareKind.allCases.compactMap { kind in
            let group = visible
                .filter { BundledWaylandSoftwareKind.kind(forClientId: $0.name) == kind }
                .sorted {
                    $0.displayName.localizedCaseInsensitiveCompare($1.displayName) == .orderedAscending
                }
            return group.isEmpty ? nil : (kind, group)
        }
    }
}
