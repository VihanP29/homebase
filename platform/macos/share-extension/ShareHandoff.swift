import Foundation

enum ShareHandoff {
    private static let maxBytes = 2048
    private static let separatorSafe = CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")

    static func webAddress(_ value: String) -> Bool {
        guard value.utf8.count <= maxBytes,
              !value.unicodeScalars.contains(where: CharacterSet.whitespacesAndNewlines.contains),
              let parts = URLComponents(string: value),
              let scheme = parts.scheme?.lowercased(),
              scheme == "http" || scheme == "https",
              let host = parts.host, !host.isEmpty,
              parts.user == nil, parts.password == nil else {
            return false
        }
        return true
    }

    static func make(url: String?, text: String?) -> URL? {
        var query = ["sender=share"]
        if let url {
            guard webAddress(url), let encoded = url.addingPercentEncoding(withAllowedCharacters: separatorSafe) else {
                return nil
            }
            query.append("url=" + encoded)
        }
        if let rawText = text {
            let value = rawText.trimmingCharacters(in: .whitespacesAndNewlines)
            // Unsupported or overlength accompanying text may be omitted; a
            // text-only share must have a nonempty, supported selection.
            if !value.isEmpty && value.utf8.count <= maxBytes,
               !value.unicodeScalars.contains(where: {
                   CharacterSet.controlCharacters.contains($0) && !["\n", "\r", "\t"].contains(String($0))
               }), let encoded = value.addingPercentEncoding(withAllowedCharacters: separatorSafe) {
                query.append("text=" + encoded)
            }
        }
        guard query.count > 1 else { return nil }
        return URL(string: "homebase-capture://review/v1?" + query.joined(separator: "&"))
    }
}
