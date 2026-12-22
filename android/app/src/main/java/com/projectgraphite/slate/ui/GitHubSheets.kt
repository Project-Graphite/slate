package com.projectgraphite.slate.ui

import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.link.GitHub
import com.projectgraphite.slate.link.Pull
import com.projectgraphite.slate.widgets.Forge
import com.projectgraphite.slate.widgets.GitHubList
import com.projectgraphite.slate.widgets.githubForge
import com.projectgraphite.slate.widgets.GitHubRow
import com.projectgraphite.slate.widgets.checksText
import com.projectgraphite.slate.widgets.entries
import com.projectgraphite.slate.widgets.mergeBlocker
import com.projectgraphite.slate.widgets.mergeLabel
import com.projectgraphite.slate.widgets.reviewText
import com.projectgraphite.slate.widgets.since
import kotlinx.serialization.json.put

abstract class GitHubBackedSheet(title: String, protected val forge: Forge) : Sheet(title, wide = true) {
    override val topics = listOf(forge.prefix)

    @Composable
    abstract fun ColumnScope.Shown(github: GitHub)

    @Composable
    override fun ColumnScope.Content() {
        val github by forge.topic(LocalSlate.current.link.topics).value.collectAsStateWithLifecycle()
        val known = github
        known?.error?.let { Text(it, color = LocalPalette.current.danger) }
        if (known == null || known.login.isEmpty()) {
            if (known?.error == null) Text("Reading ${forge.name}. This takes a few seconds.", color = LocalPalette.current.muted)
        } else Shown(known)
    }
}

@Composable
private fun OpenOnPc(url: String, text: String = "Open on the PC") {
    val slate = LocalSlate.current
    TextButton(text, Modifier.fillMaxWidth(), "monitor") { slate.act("link") { put("url", url) } }
}

@Composable
private fun Gone() = Text("This is no longer in the list.", color = LocalPalette.current.muted)

class GitHubSheet(forge: Forge = githubForge) : GitHubBackedSheet(forge.name, forge) {
    @Composable
    override fun ColumnScope.Shown(github: GitHub) {
        val sheets = LocalSheets.current
        forge.lists.forEach { list ->
            val rows = github.entries(list, forge)
            val urgent = rows.count { it.urgent }
            val detail = if (rows.isEmpty()) "Nothing waiting" else if (urgent > 0) "${rows.size}, $urgent need attention" else "${rows.size}"
            Choice(list.title, false, Modifier.fillMaxWidth(), detail) { sheets.open(GitHubListSheet(list, forge)) }
        }
        if (forge == githubForge) Choice("Start a workflow", false, Modifier.fillMaxWidth()) { sheets.open(WorkflowsSheet()) }
        OpenOnPc(forge.home(github), "Open ${forge.name} on the PC")
    }
}

class GitHubListSheet(private val list: GitHubList, forge: Forge) : GitHubBackedSheet(list.title, forge) {
    @Composable
    override fun ColumnScope.Shown(github: GitHub) {
        val slate = LocalSlate.current
        val now = rememberTick(60_000)
        val rows = github.entries(list, forge)
        if (rows.isEmpty()) Text("Nothing waiting.", color = LocalPalette.current.muted)
        rows.forEach { entry ->
            GitHubRow(entry, now) {
                entry.thread?.let { thread -> GlyphButton("check", "Mark read") { slate.act("${forge.prefix}.read") { put("thread", thread) } } }
            }
        }
    }
}

class PullSheet(private val url: String, forge: Forge) : GitHubBackedSheet("Pull request", forge) {
    @Composable
    override fun ColumnScope.Shown(github: GitHub) {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val palette = LocalPalette.current
        val now = rememberTick(60_000)
        val pull = (github.reviews + github.mine).firstOrNull { it.url == url } ?: return Gone()
        Text(pull.title, style = Type.headline)
        Text("${pull.repo} #${pull.number} by ${pull.author}, updated ${since(pull.at, now)}", color = palette.muted)
        Text(
            listOfNotNull(
                if (pull.draft) "Draft" else null,
                checksText(pull.checks) ?: "No checks",
                reviewText(pull.review),
                if (pull.conflicts) "Has conflicts" else null,
            ).joinToString(". ", postfix = "."),
            color = if (pull.checks == "failing" || pull.conflicts) palette.danger else palette.ink,
        )
        OpenOnPc(pull.url)
        if (github.runs.any { it.repo == pull.repo }) TextButton("Runs in ${pull.repo}", Modifier.fillMaxWidth(), "play") { sheets.open(RepoRunsSheet(pull.repo)) }
        val send = { act: String ->
            slate.act(act) {
                put("repo", pull.repo)
                put("number", pull.number)
                put("head", pull.head)
            }
        }
        if (pull.author != github.login && !pull.draft) HoldButton("Hold to approve", Modifier.fillMaxWidth(), "check") { send("${forge.prefix}.approve") }
        Merge(pull) { send("${forge.prefix}.merge") }
    }

    @Composable
    private fun Merge(pull: Pull, merge: () -> Unit) {
        val blocker = pull.mergeBlocker(forge)
        if (blocker == null) HoldButton(mergeLabel(pull.method), Modifier.fillMaxWidth(), "pull", merge)
        else Text("Cannot be merged from here. $blocker", color = LocalPalette.current.muted)
    }
}

class IssueSheet(private val url: String, forge: Forge) : GitHubBackedSheet("Issue", forge) {
    @Composable
    override fun ColumnScope.Shown(github: GitHub) {
        val now = rememberTick(60_000)
        val issue = github.issues.firstOrNull { it.url == url } ?: return Gone()
        Text(issue.title, style = Type.headline)
        Text("${issue.repo} #${issue.number} by ${issue.author}, updated ${since(issue.at, now)}", color = LocalPalette.current.muted)
        OpenOnPc(issue.url)
    }
}

class NotificationSheet(private val thread: String, forge: Forge) : GitHubBackedSheet("Notification", forge) {
    @Composable
    override fun ColumnScope.Shown(github: GitHub) {
        val slate = LocalSlate.current
        val sheets = LocalSheets.current
        val now = rememberTick(60_000)
        val notice = github.notifications.firstOrNull { it.thread == thread } ?: return Gone()
        Text(notice.title, style = Type.headline)
        Text("${notice.repo}, ${notice.reason}, ${since(notice.at, now)}", color = LocalPalette.current.muted)
        OpenOnPc(notice.url)
        if ((github.reviews + github.mine).any { it.url == notice.url }) TextButton("Pull request", Modifier.fillMaxWidth(), "pull") { sheets.open(PullSheet(notice.url, forge)) }
        TextButton("Mark read", Modifier.fillMaxWidth(), "check") { slate.act("${forge.prefix}.read") { put("thread", notice.thread) } }
    }
}

class RepoRunsSheet(private val repo: String) : GitHubBackedSheet("Runs", githubForge) {
    @Composable
    override fun ColumnScope.Shown(github: GitHub) {
        val now = rememberTick(60_000)
        Text(repo, color = LocalPalette.current.muted)
        github.copy(runs = github.runs.filter { it.repo == repo }).entries(GitHubList.RUNS).forEach { GitHubRow(it, now) }
    }
}

class RunSheet(private val id: Long) : GitHubBackedSheet("Workflow run", githubForge) {
    @Composable
    override fun ColumnScope.Shown(github: GitHub) {
        val slate = LocalSlate.current
        val palette = LocalPalette.current
        val now = rememberTick(60_000)
        val run = github.runs.firstOrNull { it.run == id } ?: return Gone()
        Text(run.title, style = Type.headline)
        Text("${run.name} on ${run.branch}, ${run.repo}, started ${since(run.at, now)}", color = palette.muted)
        Text(run.status.replaceFirstChar(Char::uppercase), color = if (run.status == "failing") palette.danger else palette.ink)
        OpenOnPc(run.url)
        if (run.status == "failing") HoldButton("Hold to re-run failed jobs", Modifier.fillMaxWidth(), "refresh") {
            slate.act("github.rerun") {
                put("repo", run.repo)
                put("run", run.run)
            }
        }
    }
}
