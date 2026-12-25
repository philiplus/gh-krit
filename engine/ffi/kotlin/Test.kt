// Uses the engine the way the Android app will. Run with ../test.sh kotlin
import io.github.philiplus.ghkrit.engine.*
import java.io.File
import kotlin.io.path.createTempDirectory

fun main() {
    check(checks().size == 43)
    check(archetypes().all { it.weights.values.sum() == 100.0 })

    val folder = createTempDirectory("krit").toFile()
    try {
        ProcessBuilder("git", "init", "-q", folder.path).start().waitFor()
        File(folder, "Cargo.toml").writeText("[package]\nname = \"demo\"\n")
        File(folder, "README.md").writeText("# Demo\n\nA small tool that does one thing.\n")
        GitHubAccess.none().use { nobody ->
            Repository.open(folder.path, nobody).use { repo ->
                val before = repo.critique("oss-library")
                val fixes = repo.fixes(before).filter { it.kind is FixKind.Files }
                val preview = repo.preview(fixes)
                check(repo.isFolder() && repo.canSendFiles() && preview.any { it.path == "AGENTS.md" })
                val written = repo.applyFiles(fixes) as Applied.Files
                check(written.v1.size == preview.size)
                val after = Repository.open(folder.path, nobody).use { it.critique("oss-library") }
                check(after.score > before.score + 15) { "${before.score} -> ${after.score}" }
            }
            fails<KritException.Other> { Repository.open("not a repo", nobody) }
            fails<KritException.SignIn> { Repository.open("cli/cli", nobody) }
        }
    } finally {
        folder.deleteRecursively()
    }

    val token = System.getenv("KRIT_TEST_TOKEN")
    if (token.isNullOrEmpty()) return println("ok, without GitHub (KRIT_TEST_TOKEN isn't set)")
    GitHubAccess.fromToken(null, token).use { access ->
        Repository.open("philiplus/gh-krit", access).use { repo ->
            val c = repo.critique()
            check(c.findings.size == 43 && c.score > 0 && !repo.isFolder())
            println("ok, with GitHub: ${c.name} ${Math.round(c.score)}/100 ${c.grade}")
        }
    }
}

inline fun <reified E : Exception> fails(what: () -> Unit) {
    try {
        what()
    } catch (e: Exception) {
        check(e is E && !e.message.isNullOrBlank()) { "wrong error: $e" }
        return
    }
    error("should have failed")
}
