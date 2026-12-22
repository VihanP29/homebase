import Cocoa
import UniformTypeIdentifiers

@objc(HomebaseShareViewController)
final class ShareViewController: NSViewController {
    private let send = NSButton(title: "Review in Homebase", target: nil, action: nil)
    private let cancel = NSButton(title: "Cancel", target: nil, action: nil)
    private let status = NSTextField(wrappingLabelWithString: "Review the selected link or text in Homebase before saving it.")
    private var sending = false

    override func loadView() {
        send.target = self
        send.action = #selector(sendSelection)
        cancel.target = self
        cancel.action = #selector(cancelShare)
        cancel.keyEquivalent = "\u{1b}"

        let buttons = NSStackView(views: [cancel, send])
        buttons.orientation = .horizontal
        buttons.spacing = 8
        let content = NSStackView(views: [status, buttons])
        content.orientation = .vertical
        content.alignment = .leading
        content.spacing = 16
        content.translatesAutoresizingMaskIntoConstraints = false

        let container = NSView()
        container.addSubview(content)
        NSLayoutConstraint.activate([
            container.widthAnchor.constraint(equalToConstant: 360),
            content.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 20),
            content.trailingAnchor.constraint(equalTo: container.trailingAnchor, constant: -20),
            content.topAnchor.constraint(equalTo: container.topAnchor, constant: 20),
            content.bottomAnchor.constraint(equalTo: container.bottomAnchor, constant: -20),
            status.widthAnchor.constraint(equalTo: content.widthAnchor),
        ])
        view = container
    }

    @objc private func cancelShare() {
        guard !sending else { return }
        extensionContext?.cancelRequest(withError: NSError(domain: NSCocoaErrorDomain, code: NSUserCancelledError))
    }

    @objc private func sendSelection() {
        guard !sending, let context = extensionContext else { return }
        sending = true
        send.isEnabled = false
        cancel.isEnabled = false
        status.stringValue = "Preparing the selected content…"

        let items = context.inputItems.prefix(8).compactMap { $0 as? NSExtensionItem }
        let providers = items.flatMap { Array(($0.attachments ?? []).prefix(8)) }
        let sharedText = items.compactMap { $0.attributedContentText?.string }.first
        if let provider = providers.first(where: { $0.hasItemConformingToTypeIdentifier(UTType.url.identifier) }) {
            provider.loadItem(forTypeIdentifier: UTType.url.identifier) { [weak self] value, _ in
                let address = (value as? URL)?.absoluteString ?? value as? String
                DispatchQueue.main.async {
                    guard let self else { return }
                    guard let address, ShareHandoff.webAddress(address) else {
                        self.fail("Select a web link or plain text to share.")
                        return
                    }
                    self.openHomebase(url: address, text: sharedText)
                }
            }
        } else if let provider = providers.first(where: { $0.hasItemConformingToTypeIdentifier(UTType.plainText.identifier) }) {
            provider.loadItem(forTypeIdentifier: UTType.plainText.identifier) { [weak self] value, _ in
                let text = value as? String ?? (value as? NSAttributedString)?.string ?? sharedText
                DispatchQueue.main.async { self?.openHomebase(url: nil, text: text) }
            }
        } else {
            openHomebase(url: nil, text: sharedText)
        }
    }

    private func openHomebase(url: String?, text: String?) {
        guard let handoff = ShareHandoff.make(url: url, text: text) else {
            fail("The selection is empty, unsupported, or too long. Share a web link or up to 2 KB of plain text.")
            return
        }

        let extensionBundle = Bundle(for: Self.self)
        let appURL = extensionBundle.bundleURL
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
        guard appURL.pathExtension == "app",
              let application = Bundle(url: appURL),
              let identifier = application.bundleIdentifier,
              extensionBundle.bundleIdentifier == identifier + ".share" else {
            fail("The containing Homebase app is unavailable.")
            return
        }

        let configuration = NSWorkspace.OpenConfiguration()
        configuration.activates = true
        configuration.promptsUserIfNeeded = false
        NSWorkspace.shared.open([handoff], withApplicationAt: appURL, configuration: configuration) { [weak self] app, error in
            let sent = app != nil && error == nil
            DispatchQueue.main.async {
                guard let self else { return }
                if sent {
                    self.extensionContext?.completeRequest(returningItems: [], completionHandler: nil)
                } else {
                    self.fail("Homebase couldn’t open the review. Open Homebase and try sharing again.")
                }
            }
        }
    }

    private func fail(_ message: String) {
        status.stringValue = message
        sending = false
        send.isEnabled = true
        cancel.isEnabled = true
    }
}
