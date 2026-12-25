// Uses the engine the way the macOS and iPhone apps will. Run with ../test.sh swift
import Foundation

func check(_ ok: Bool, _ what: String) {
    if !ok {
        print("failed: \(what)")
        exit(1)
    }
}

check(checks().count == 43, "43 checks")
check(archetypes().allSatisfy { $0.weights.values.reduce(0, +) == 100 }, "weights")

let folder = FileManager.default.temporaryDirectory.appendingPathComponent("krit-\(UUID().uuidString)")
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: folder) }
try "# Demo\n\nA small tool that does one thing.\n".write(to: folder.appendingPathComponent("README.md"), atomically: true, encoding: .utf8)

let nobody = GitHubAccess.none()
let repo = try Repository.open(target: folder.path, access: nobody)
let before = try repo.critique(archetype: "oss-library")
let fixes = repo.fixes(critique: before).filter { if case .files = $0.kind { true } else { false } }
let preview = try repo.preview(fixes: fixes)
guard case .files(let written) = try repo.applyFiles(fixes: fixes) else { fatalError("no files") }
check(written.count == preview.count, "every previewed file is written")
let after = try Repository.open(target: folder.path, access: nobody).critique(archetype: "oss-library")
check(after.score > before.score + 15, "score goes up: \(before.score) -> \(after.score)")

do {
    _ = try Repository.open(target: "cli/cli", access: nobody)
    check(false, "GitHub needs an account")
} catch KritError.SignIn(let message) {
    check(!message.isEmpty, "the error has a message")
}

final class Memory: SecretStore, @unchecked Sendable {
    var secret: String?
    init(_ secret: String?) { self.secret = secret }
    func load() throws -> String? { secret }
    func save(secret: String) throws { self.secret = secret }
    func clear() throws { secret = nil }
}
let memory = Memory("something")
try signOut(store: memory)
check(memory.secret == nil, "signing out clears the store")
check(try signedIn(store: memory) == nil, "nobody is signed in")
print("ok")
