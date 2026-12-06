#if !SWIFT_PACKAGE && (os(macOS) || os(iOS) || os(tvOS) || os(visionOS))
import SwiftUI
import WawonaUIContracts
#if os(macOS)
import AppKit
#elseif canImport(UIKit)
import UIKit
#endif

/// Settings → Permissions detail. Inventory rows come from
/// `PreferencesSectionsBuilder.permissionsItems()` (Launch Agents, Open at
/// Login, Updates). This view owns Privacy deep links so WawonaUI does not
/// import WawonaApple (no module cycle).
struct WWNPermissionsSettingsView: View {
    let section: WWNPreferencesSection
    @ObservedObject var model: WWNSettingsValueModel
    @State private var statusMessage = ""

    private var sectionAccent: Color {
        WawonaSettingsHubChrome.accentColor(for: .permissions)
    }

    var body: some View {
        Form {
            privacySection
            if !section.items.isEmpty {
                Section {
                    ForEach(Array(section.items.enumerated()), id: \.offset) { _, item in
                        WWNSettingsRowView(item: item, model: model)
                            .backport.visibleRowSeparator()
                    }
                } header: {
                    Text("Startup, tray, and updates")
                        .foregroundColor(sectionAccent)
                }
            }
            if !statusMessage.isEmpty {
                Section {
                    Text(statusMessage)
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                        .accessibility(identifier: "wwn.settings.permissions.status")
                }
            }
        }
        #if os(macOS)
        .backport.groupedForm()
        #endif
        .settingsSectionAccent(sectionAccent)
        .backport.tint(sectionAccent)
        .accessibility(identifier: WWNA11y.settingsPermissions)
    }

    @ViewBuilder
    private var privacySection: some View {
        Section {
            privacyButton(
                title: "Screen Recording",
                pane: "Privacy_ScreenCapture",
                id: "wwn.settings.permissions.screen"
            )
            privacyButton(
                title: "Accessibility",
                pane: "Privacy_Accessibility",
                id: "wwn.settings.permissions.accessibility"
            )
            privacyButton(
                title: "Microphone",
                pane: "Privacy_Microphone",
                id: "wwn.settings.permissions.microphone"
            )
            privacyButton(
                title: "Camera",
                pane: "Privacy_Camera",
                id: "wwn.settings.permissions.camera"
            )
        } header: {
            Text("Privacy")
                .foregroundColor(sectionAccent)
        } footer: {
            Text(privacyFooter)
        }
    }

    private var privacyFooter: String {
        #if os(macOS)
        return "Grants live in System Settings → Privacy & Security. Wawona only deep-links."
        #elseif os(iOS) || os(visionOS)
        return "Grants live in the iOS Settings app for Wawona. Tap a row to open."
        #else
        return "Host privacy grants are managed by the system."
        #endif
    }

    @ViewBuilder
    private func privacyButton(title: String, pane: String, id: String) -> some View {
        Button {
            openPrivacy(pane: pane)
        } label: {
            HStack {
                Text(title)
                Spacer()
                Image(systemName: "arrow.up.forward.app")
                    .foregroundStyle(.secondary)
            }
        }
        .accessibility(identifier: id)
    }

    private func openPrivacy(pane: String) {
        #if os(macOS)
        let candidates = [
            "x-apple.systempreferences:com.apple.preference.security?\(pane)",
            "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?\(pane)",
        ]
        for raw in candidates {
            if let url = URL(string: raw), NSWorkspace.shared.open(url) {
                statusMessage = "Opened System Settings."
                return
            }
        }
        statusMessage = "Could not open System Settings."
        #elseif os(iOS) || os(visionOS)
        if let url = URL(string: UIApplication.openSettingsURLString) {
            UIApplication.shared.open(url)
            statusMessage = "Opened Settings."
        }
        #else
        _ = pane
        statusMessage = "Privacy deep link unavailable on this host."
        #endif
    }
}
#endif
