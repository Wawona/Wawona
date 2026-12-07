#if os(watchOS)
import Foundation
import SwiftUI
import WawonaModel
import WawonaUIContracts

/// Add / Edit Machine. Same `MachineEditorValidation.visibleFields` catalog as iOS/macOS.
/// Input (Touch Input Type) is Machine Settings only; do not show it here.
struct MachineEditorView: View {
    @ObservedObject var profileStore: MachineProfileStore
    let existingProfile: MachineProfile?

    @Environment(\.dismiss) var dismiss

    @State var name: String
    @State var type: MachineType
    @State var nativeShellKind: NativeShellKind
    @State var nativeShellUseSSH: Bool
    @State var sshHost: String
    @State var sshUser: String
    @State var sshPort: Int
    @State var sshPassword: String
    @State var sshAuthMethod: Int
    @State var sshKeyPath: String
    @State var sshKeyPassphrase: String
    @State var remoteCommand: String
    @State var waypipeEnabled: Bool
    @State var wasmCommand: String
    @State var wasmModulePath: String
    @State var wasmPackage: String
    @State private var keygenMessage: String?
    @State private var wasmCatalogResults: [WatchWasmHit] = []
    @State private var wasmCatalogNote: String?
    @State private var wasmCatalogLoading = false

    private var isEditing: Bool { existingProfile != nil }

    private var editorNavigationTitle: String {
        if isEditing {
            let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
            return trimmed.isEmpty ? "Edit Machine" : trimmed
        }
        return name.isEmpty ? "New Machine" : name
    }
    private var isNative: Bool { type == .native || type == .wasm || type.isSSH }
    private var isWasm: Bool { isNative && nativeShellKind == .wasm }
    private var isSSH: Bool { isNative && nativeShellKind.allowsSSH && nativeShellUseSSH }

    private var contractState: MachineEditorState {
        persistableEditorState()
    }

    private var visibleFields: [MachineEditorFieldID] {
        MachineEditorValidation.visibleFields(for: contractState)
    }

    private func shows(_ field: MachineEditorFieldID) -> Bool {
        visibleFields.contains(field)
    }

    private var hasValidationIssues: Bool {
        var state = persistableEditorState()
        if state.name.trimmingCharacters(in: CharacterSet.whitespacesAndNewlines).isEmpty {
            state.name = "Unnamed Machine"
        }
        return !MachineProfileDomain.validate(state).isEmpty
    }

    init(profileStore: MachineProfileStore, profile: MachineProfile? = nil) {
        self.profileStore = profileStore
        self.existingProfile = profile
        let state = MachineEditorDomain.machineEditorState(from: profile)
        _name = State(initialValue: state.name)
        let parsed = MachineType(rawValue: state.typeRawValue) ?? .native
        if parsed == .container || parsed == .virtualMachine {
            _type = State(initialValue: .native)
        } else {
            _type = State(initialValue: parsed)
        }
        let kind = NativeShellKind(rawValue: state.nativeShellKindRawValue) ?? .terminal
        _nativeShellKind = State(initialValue: kind == .wayland ? .terminal : kind)
        _nativeShellUseSSH = State(initialValue: state.nativeShellUseSSH)
        _sshHost = State(initialValue: state.sshHost)
        _sshUser = State(initialValue: state.sshUser)
        _sshPort = State(initialValue: MachineEditorValidation.normalizedPort(from: state))
        _sshPassword = State(initialValue: state.sshPassword)
        _sshAuthMethod = State(initialValue: state.sshAuthMethod)
        _sshKeyPath = State(initialValue: state.sshKeyPath)
        _sshKeyPassphrase = State(initialValue: state.sshKeyPassphrase)
        _remoteCommand = State(initialValue: state.remoteCommand)
        _waypipeEnabled = State(initialValue: state.waypipeEnabled)
        _wasmCommand = State(initialValue: state.wasmCommand)
        _wasmModulePath = State(initialValue: state.wasmModulePath)
        _wasmPackage = State(initialValue: state.wasmPackage)
    }

    var body: some View {
        NavigationStack {
            Form {
                if shows(.name) || shows(.type) {
                    Section("Profile") {
                        if shows(.name) {
                            TextField("Unnamed Machine", text: $name)
                        }
                        if shows(.type) {
                            Picker("Type", selection: $type) {
                                ForEach(PlatformCapabilities.availableMachineTypes, id: \.self) { t in
                                    Label(t.userFacingName, systemImage: t.symbolName).tag(t)
                                }
                            }
                            .pickerStyle(.navigationLink)
                        }
                    }
                }

                if isWasm {
                    Section {
                        if shows(.wasmCommand) {
                            TextField("wasm hello-wasi-gui", text: $wasmCommand)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                        }
                        if shows(.wasmPackage) {
                            TextField("Package", text: $wasmPackage)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                        }
                        Button(wasmCatalogLoading ? "Searching…" : "Search catalog") {
                            searchWasmCatalog()
                        }
                        .disabled(wasmCatalogLoading)
                        ForEach(wasmCatalogResults) { pkg in
                            Button {
                                wasmPackage = pkg.name
                                wasmCommand = "wasm \(pkg.name)"
                                downloadWasmPackage(pkg)
                            } label: {
                                VStack(alignment: .leading) {
                                    Text(pkg.name)
                                    if !pkg.summary.isEmpty {
                                        Text(pkg.summary).font(.caption2).foregroundStyle(.secondary)
                                    }
                                }
                            }
                        }
                        if shows(.wasmModulePath) {
                            TextField("Local .wasm", text: $wasmModulePath)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                        }
                        ForEach(WasmLaunch.listLocalModules(), id: \.path) { url in
                            Button(url.lastPathComponent) {
                                wasmModulePath = url.path
                                wasmCommand = "wasm \(url.path)"
                            }
                        }
                        if let wasmCatalogNote {
                            Text(wasmCatalogNote).font(.caption2)
                        }
                    } header: {
                        Text("Wasm")
                    } footer: {
                        Text("Same as native shell: wasm hello-wasi-gui. Search /wasm/v1 or pick a local module.")
                    }
                }

                if isNative {
                    Section {
                        Picker("Session", selection: $nativeShellKind) {
                            ForEach(NativeShellKind.selectableCases, id: \.self) { kind in
                                Text(kind.userFacingName).tag(kind)
                            }
                        }
                        .pickerStyle(.navigationLink)
                        if nativeShellKind.allowsSSH {
                            Toggle("Use SSH", isOn: $nativeShellUseSSH)
                        }
                        if nativeShellKind == .terminal || nativeShellKind == .waypipe {
                            TextField(
                                nativeShellKind == .waypipe ? "Remote command" : "Custom Command",
                                text: $remoteCommand
                            )
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        }
                    } footer: {
                        Text(sessionFootnote)
                    }
                }

                if isSSH {
                    Section("Remote Host") {
                        if shows(.sshHost) {
                            TextField(MachineEditorValidation.metadata(for: .sshHost).label, text: $sshHost)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                        }
                        if shows(.sshUser) {
                            TextField(MachineEditorValidation.metadata(for: .sshUser).label, text: $sshUser)
                                .textInputAutocapitalization(.never)
                                .autocorrectionDisabled()
                        }
                        if shows(.sshPort) {
                            TextField(
                                MachineEditorValidation.metadata(for: .sshPort).label,
                                value: Binding(
                                    get: { min(max(sshPort, 1), 65_535) },
                                    set: { sshPort = min(max($0, 1), 65_535) }
                                ),
                                format: .number
                            )
                        }
                        if shows(.sshAuthMethod) {
                            Picker(MachineEditorValidation.metadata(for: .sshAuthMethod).label, selection: $sshAuthMethod) {
                                Text("Password").tag(0)
                                Text("Public Key").tag(1)
                            }
                        }
                        if shows(.sshPassword), sshAuthMethod == 0 {
                            SecureField(MachineEditorValidation.metadata(for: .sshPassword).label, text: $sshPassword)
                        }
                        if sshAuthMethod == 1 {
                            if shows(.sshKeyPath) {
                                TextField(MachineEditorValidation.metadata(for: .sshKeyPath).label, text: $sshKeyPath)
                                    .textInputAutocapitalization(.never)
                                    .autocorrectionDisabled()
                            }
                            if shows(.sshKeyPassphrase) {
                                SecureField(
                                    MachineEditorValidation.metadata(for: .sshKeyPassphrase).label,
                                    text: $sshKeyPassphrase
                                )
                            }
                            Button("Generate Key") {
                                do {
                                    let path = try WWNSSHKeygen.generateKeyType(
                                        "ed25519",
                                        passphrase: sshKeyPassphrase
                                    )
                                    sshKeyPath = path
                                    sshAuthMethod = 1
                                    keygenMessage = "Created \(path)"
                                } catch {
                                    keygenMessage = error.localizedDescription
                                }
                            }
                            if let keygenMessage {
                                Text(keygenMessage).font(.caption2)
                            }
                        }
                    }

                    if shows(.remoteCommand) {
                        Section {
                            TextField(
                                type == .sshWaypipe ? "e.g. foot (on the guest)" : "e.g. bash -l",
                                text: $remoteCommand
                            )
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        } header: {
                            Text(type == .sshWaypipe ? "Waypipe Remote Command" : "SSH Command")
                        }
                    }

                    if shows(.waypipeEnabled) {
                        Section("Remote Session") {
                            Toggle(
                                MachineEditorValidation.metadata(for: .waypipeEnabled).label,
                                isOn: $waypipeEnabled
                            )
                        }
                    }
                }
            }
            .navigationTitle(editorNavigationTitle)
            .navigationBarBackButtonHidden(true)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button(action: { dismiss() }) {
                        Image(systemName: "xmark")
                    }
                    .accessibilityLabel("Cancel")
                    .accessibilityIdentifier("wwn.machines.editor.cancel")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button(action: save) {
                        Image(systemName: "checkmark")
                            .font(.body.weight(.semibold))
                            .foregroundStyle(.white)
                            .frame(width: 32, height: 32)
                            .background(Circle().fill(Color.blue))
                    }
                    .buttonStyle(.plain)
                    .disabled(hasValidationIssues)
                    .accessibilityLabel("Save")
                    .accessibilityIdentifier("wwn.machines.editor.save")
                }
            }
        }
    }

    private func persistableEditorState() -> MachineEditorState {
        let base = MachineEditorDomain.machineEditorState(from: existingProfile)
        return MachineEditorState(
            id: existingProfile?.id ?? base.id,
            name: name,
            typeRawValue: "native",
            nativeShellKindRawValue: nativeShellKind.rawValue,
            nativeShellUseSSH: nativeShellKind.allowsSSH && nativeShellUseSSH,
            selectedLauncherName: nativeShellKind == .wasm ? "wawona-wasm" : "wawona-shell",
            sshHost: MachineProfileDomain.sanitizeSSHHost(sshHost),
            sshUser: sshUser,
            sshPortText: String(MachineProfileDomain.normalizeSSHPort(String(sshPort))),
            sshPassword: sshPassword,
            sshAuthMethod: sshAuthMethod,
            sshKeyPath: sshKeyPath,
            sshKeyPassphrase: sshKeyPassphrase,
            remoteCommand: remoteCommand,
            inputProfile: base.inputProfile,
            bundledAppID: nativeShellKind == .wasm ? "wawona-wasm" : "wawona-shell",
            waypipeEnabled: waypipeEnabled,
            wasmCommand: wasmCommand,
            wasmModulePath: wasmModulePath,
            wasmPackage: wasmPackage
        )
    }

    private func searchWasmCatalog() {
        wasmCatalogLoading = true
        wasmCatalogNote = nil
        let query = wasmPackage
        Task {
            do {
                wasmCatalogResults = try await Task.detached {
                    try WasmLaunch.searchCatalog(query).map {
                        WatchWasmHit(
                            id: $0.id,
                            name: $0.name,
                            version: $0.version,
                            summary: $0.summary
                        )
                    }
                }.value
                if wasmCatalogResults.isEmpty {
                    wasmCatalogNote = "No packages in /wasm/v1 match."
                }
            } catch {
                wasmCatalogNote = error.localizedDescription
            }
            wasmCatalogLoading = false
        }
    }

    private func downloadWasmPackage(_ pkg: WatchWasmHit) {
        wasmCatalogLoading = true
        Task {
            do {
                wasmModulePath = try await Task.detached {
                    try WasmLaunch.downloadPackage(name: pkg.name)
                }.value
                wasmCatalogNote = "Saved \(pkg.name) to the Wawona folder."
            } catch {
                wasmCatalogNote = error.localizedDescription
            }
            wasmCatalogLoading = false
        }
    }

    private var sessionFootnote: String {
        switch nativeShellKind {
        case .wasm:
            return "Relay wasm on this Watch. SHM only. GPU wasm is blocked."
        case .waypipe:
            return "Waypipe into this Watch. SSH is optional."
        case .terminal, .wayland:
            return "Wawona Terminal uses the Watch app container. ls and cd start at HOME."
        }
    }

    private func save() {
        let state = persistableEditorState()
        if isSSH && !MachineProfileDomain.validate(state).isEmpty {
            return
        }
        var profile = MachineEditorDomain.profile(from: state)
        if profile.name.isEmpty {
            profile.name = "Unnamed Machine"
        }
        if let baseline = existingProfile {
            profile.favorite = baseline.favorite
            profile.runtimeOverrides.renderer = baseline.runtimeOverrides.renderer
            profile.runtimeOverrides.inputProfile = baseline.runtimeOverrides.inputProfile
            profile.runtimeOverrides.autoScale = baseline.runtimeOverrides.autoScale
            profile.runtimeOverrides.forceSSD = baseline.runtimeOverrides.forceSSD
            profile.runtimeOverrides.renderMacOSPointer = baseline.runtimeOverrides.renderMacOSPointer
            profile.runtimeOverrides.nestedCompositorCursor = baseline.runtimeOverrides.nestedCompositorCursor
            profile.runtimeOverrides.colorOperations = baseline.runtimeOverrides.colorOperations
            profile.runtimeOverrides.waylandDisplay = baseline.runtimeOverrides.waylandDisplay
            profile.runtimeOverrides.logLevel = baseline.runtimeOverrides.logLevel
            profile.runtimeOverrides.shakeToCloseEnabled = baseline.runtimeOverrides.shakeToCloseEnabled
            profile.runtimeOverrides.swipeBackToCloseEnabled = baseline.runtimeOverrides.swipeBackToCloseEnabled
            profile.runtimeOverrides.resizeDisplayForVirtualKeyboard =
                baseline.runtimeOverrides.resizeDisplayForVirtualKeyboard
            profile.runtimeOverrides.waypipeSSHPassword = baseline.runtimeOverrides.waypipeSSHPassword
        }
        profileStore.upsert(profile)
        dismiss()
    }
}
private struct WatchWasmHit: Identifiable {
    let id: String
    let name: String
    let version: String
    let summary: String
}
#endif
