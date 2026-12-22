import Foundation

@main
struct CheckShareHandoff {
    static func main() {
        let source = "https://example.test/path?q=first+second&f=%23#tag"
        let expectedText = "One + two\nSynthetic"
        let handoff = ShareHandoff.make(url: source, text: " \(expectedText) ")!
        let parts = URLComponents(url: handoff, resolvingAgainstBaseURL: false)!
        precondition(parts.scheme == "homebase-capture" && parts.host == "review" && parts.path == "/v1")
        precondition(parts.percentEncodedQuery!.contains("%2B"))
        precondition(parts.queryItems?.first(where: { $0.name == "url" })?.value == source)
        precondition(parts.queryItems?.first(where: { $0.name == "text" })?.value == expectedText)
        precondition(ShareHandoff.make(url: "file:///private/tmp/example.txt", text: nil) == nil)
        precondition(ShareHandoff.make(url: "https://user:password@example.test", text: nil) == nil)
        precondition(ShareHandoff.make(url: nil, text: String(repeating: "x", count: 2049)) == nil)
        precondition(ShareHandoff.make(url: nil, text: "text\u{0000}path") == nil)
        print("Share handoff payload checks passed")
    }
}
