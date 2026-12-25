import AgentPulseLink
import AgentPulsePhone
import SwiftUI
import UIKit
import VisionKit

/// Pairing (docs/mobile.md, "Pairing"): scan or paste the link, confirm the Mac and relay,
/// show the six-digit code, wait for the Mac's first state.
struct PairView: View {
    enum Step {
        case scan
        case confirm(PairingLink)
        case code(String, Pairing)
    }

    let request: PairRequest
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var step = Step.scan
    @State private var pasted = ""
    @State private var error: String?
    @State private var working = false
    @ScaledMetric(relativeTo: .largeTitle) private var codeSize = 56.0

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                ScreenHeader(title: String(localized: "Pair a Mac")) {
                    EmptyView()
                } trailing: {
                    RoundButton(title: "Cancel", systemImage: "xmark") { dismiss() }
                }
                .padding(.bottom, 18)
                switch step {
                case .scan: scan
                case .confirm(let link): confirm(link)
                case .code(let code, let pairing): codeView(code, pairing)
                }
            }
            .frame(maxHeight: .infinity, alignment: .top)
            .background(Theme.ground)
            .navigationTitle("Pair a Mac")
            .modifier(HeaderBar(split: false))
        }
        .onAppear {
            if let s = request.step {
                step = s
            } else if let link = request.link {
                take(link)
            }
        }
    }

    // MARK: Scan or paste

    @ViewBuilder private var scan: some View {
        if DataScannerViewController.isSupported && DataScannerViewController.isAvailable {
            Scanner { take($0) }
                .ignoresSafeArea(edges: .bottom)
                .overlay(alignment: .bottom) {
                    Text(error ?? String(localized: "Point the camera at the code on your Mac."))
                        .scaledFont(15)
                        .foregroundStyle(Theme.ink)
                        .card()
                        .padding(20)
                }
        } else {
            ScrollView {
                VStack(alignment: .leading, spacing: 22) {
                    CardSection(title: "Pairing link") {
                        TextField(text: $pasted, prompt: Text(verbatim: "agentpulse://pair?…"), axis: .vertical) {
                            Text("Pairing link")
                        }
                            .lineLimit(3...6)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                            .font(.callout.monospaced())
                            .padding(.vertical, 10)
                            .cardRow()
                        CardDivider()
                        PasteButton(payloadType: String.self) { strings in
                            if let s = strings.first { pasted = s }
                        }
                        .cardRow()
                    } footer: {
                        Text("The camera isn't available. On your Mac, copy the link under the pairing code and paste it here.")
                    }
                    if let error {
                        Label(error, systemImage: "exclamationmark.triangle")
                            .scaledFont(15)
                            .foregroundStyle(Theme.ink)
                            .card()
                    }
                    PrimaryButton(title: "Continue") { take(pasted) }
                        .disabled(pasted.isEmpty)
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 24)
            }
        }
    }

    private func take(_ string: String) {
        do {
            let link = try PairingLink(string.trimmingCharacters(in: .whitespacesAndNewlines))
            error = nil
            step = .confirm(link)
            #if DEBUG
            // scripts/e2e-ios.sh: no taps in the simulator.
            if UserDefaults.standard.bool(forKey: "AgentPulseE2EAutoConfirm") { pair(link) }
            #endif
        } catch {
            self.error = String(localized: "That isn't an AgentPulse pairing link.")
        }
    }

    // MARK: Confirm

    private func confirm(_ link: PairingLink) -> some View {
        ScrollView {
            VStack(spacing: 22) {
                VStack(spacing: 16) {
                    Image(systemName: "laptopcomputer")
                        .scaledFont(30)
                        .foregroundStyle(Theme.ink)
                        .frame(width: 64, height: 64)
                        .background(Theme.sky, in: .rect(cornerRadius: 16, style: .continuous))
                        .accessibilityHidden(true)
                    Text("Pair with \(link.macName)?")
                        .scaledFont(25, .semibold)
                        .tracking(-0.5)
                        .foregroundStyle(Theme.ink)
                        .multilineTextAlignment(.center)
                    LabeledContent("Relay", value: link.relay.host() ?? link.relay.absoluteString)
                        .scaledFont(17)
                        .foregroundStyle(Theme.ink)
                        .padding(.vertical, 14)
                        .padding(.horizontal, 18)
                        .background(Theme.pill, in: .rect(cornerRadius: 16, style: .continuous))
                    Text("Pair only with a Mac you own. It will send its agents' status to this \(UIDevice.current.model), end-to-end encrypted.")
                        .scaledFont(15)
                        .foregroundStyle(Theme.muted)
                        .multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity)
                .card()
                .rise()
                if let error {
                    Label(error, systemImage: "exclamationmark.triangle")
                        .scaledFont(15)
                        .foregroundStyle(Theme.ink)
                        .card()
                }
                PrimaryButton(title: "Pair") { pair(link) }
                    .disabled(working)
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
        }
    }

    private func pair(_ link: PairingLink) {
        guard !working, !model.offline else { return }
        working = true
        Task {
            defer { working = false }
            do {
                let (code, pairing) = try await model.client.pair(link: link.string, phoneName: UIDevice.current.name)
                model.reload()
                step = .code(code, pairing)
            } catch {
                self.error = error.localizedDescription
            }
        }
    }

    // MARK: Code

    private func codeView(_ code: String, _ pairing: Pairing) -> some View {
        let spaced = "\(code.prefix(3)) \(code.suffix(3))"
        return ScrollView {
            VStack(spacing: 20) {
                Text("Check that your Mac shows")
                    .scaledFont(17, .medium)
                    .foregroundStyle(Theme.ink)
                Text(spaced)
                    .font(.system(size: codeSize, weight: .semibold))
                    .tracking(-0.5)
                    .monospacedDigit()
                    .foregroundStyle(Theme.ink)
                    .accessibilityLabel(code.map(String.init).joined(separator: " "))
                Text("Then confirm on your Mac.")
                    .scaledFont(15)
                    .foregroundStyle(Theme.muted)
                if let error {
                    Label(error, systemImage: "exclamationmark.triangle")
                        .scaledFont(15)
                        .foregroundStyle(Theme.ink)
                } else {
                    ProgressView("Waiting for \(pairing.macName)")
                        .scaledFont(15)
                        .foregroundStyle(Theme.muted)
                }
            }
            .frame(maxWidth: .infinity)
            .card()
            .rise()
            .padding(.horizontal, 20)
        }
        .task { await waitForState(pairing) }
    }

    /// `GET down` every 2 s until the Mac confirms and its first state arrives.
    private func waitForState(_ pairing: Pairing) async {
        guard !model.offline else { return }
        while !Task.isCancelled {
            try? await Task.sleep(for: .seconds(2))
            do {
                let p = try await model.client.fetchDown(pairing)
                guard p.lastState != nil else { continue }
                model.added(p)
                dismiss()
                model.path = [p.id]
                return
            } catch PhoneError.removed {
                error = String(localized: "Your Mac declined or removed the pairing.")
                return
            } catch {
                // Offline for a moment; keep waiting.
            }
        }
    }
}

/// VisionKit's QR scanner; calls `found` once with the first AgentPulse link.
private struct Scanner: UIViewControllerRepresentable {
    let found: @MainActor (String) -> Void

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let scanner = DataScannerViewController(
            recognizedDataTypes: [.barcode(symbologies: [.qr])], isHighlightingEnabled: true)
        scanner.delegate = context.coordinator
        return scanner
    }

    func updateUIViewController(_ scanner: DataScannerViewController, context: Context) {
        if !scanner.isScanning { try? scanner.startScanning() }
    }

    func makeCoordinator() -> Coordinator { Coordinator(found: found) }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        let found: @MainActor (String) -> Void
        init(found: @escaping @MainActor (String) -> Void) { self.found = found }

        func dataScanner(
            _ scanner: DataScannerViewController, didAdd added: [RecognizedItem], allItems: [RecognizedItem]
        ) {
            for case .barcode(let code) in added {
                if let s = code.payloadStringValue, s.lowercased().hasPrefix("agentpulse://pair") {
                    scanner.stopScanning()
                    found(s)
                    return
                }
            }
        }
    }
}
