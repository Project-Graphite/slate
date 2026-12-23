package com.projectgraphite.slate.widgets

import androidx.compose.runtime.remember
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.projectgraphite.slate.LocalSlate
import com.projectgraphite.slate.board.GITHUB_COUNTS
import com.projectgraphite.slate.board.GITHUB_LIST
import com.projectgraphite.slate.board.KeyAction
import com.projectgraphite.slate.board.Tile
import com.projectgraphite.slate.board.get
import com.projectgraphite.slate.board.shows
import com.projectgraphite.slate.link.GitHub
import com.projectgraphite.slate.link.Pull
import com.projectgraphite.slate.link.Topic
import com.projectgraphite.slate.link.Topics
import com.projectgraphite.slate.ui.Card
import com.projectgraphite.slate.ui.ControlShape
import com.projectgraphite.slate.ui.GitHubListSheet
import com.projectgraphite.slate.ui.GitHubSheet
import com.projectgraphite.slate.ui.Glyph
import com.projectgraphite.slate.ui.Hint
import com.projectgraphite.slate.ui.IssueSheet
import com.projectgraphite.slate.ui.Line
import com.projectgraphite.slate.ui.LocalPalette
import com.projectgraphite.slate.ui.LocalSheets
import com.projectgraphite.slate.ui.NotificationSheet
import com.projectgraphite.slate.ui.PullSheet
import com.projectgraphite.slate.ui.RunSheet
import com.projectgraphite.slate.ui.Sheet
import com.projectgraphite.slate.ui.Type
import com.projectgraphite.slate.ui.rememberPress
import com.projectgraphite.slate.ui.rememberTick
import java.time.Instant

enum class GitHubList(val title: String, val icon: String) {
    REVIEWS("Review requests", "bell"),
    PULLS("My pull requests", "pull"),
    NOTIFICATIONS("Notifications", "message"),
    RUNS("Workflow runs", "play"),
    ISSUES("Assigned issues", "info"),
}

class Forge(val name: String, val prefix: String, val lists: List<GitHubList>, val home: (GitHub) -> String, val topic: Topics.() -> Topic<GitHub>)

val githubForge = Forge("GitHub", "github", GitHubList.entries, { "https://github.com" }) { github }

val giteaForge = Forge("Gitea", "gitea", GitHubList.entries - GitHubList.RUNS, { it.home }) { people.gitea }

class GitHubEntry(val key: String, val icon: String, val title: String, val detail: String, val at: String, val urgent: Boolean, val thread: String? = null, val sheet: () -> Sheet)

fun GitHub.entries(list: GitHubList, forge: Forge = githubForge): List<GitHubEntry> = when (list) {
    GitHubList.REVIEWS -> reviews.map { it.entry(list, forge) }
    GitHubList.PULLS -> mine.map { it.entry(list, forge) }
    GitHubList.ISSUES -> issues.map { GitHubEntry("issue ${it.url}", list.icon, it.title, "${it.repo} #${it.number}", it.at, false) { IssueSheet(it.url, forge) } }
    GitHubList.NOTIFICATIONS -> notifications.map { GitHubEntry("notice ${it.thread}", list.icon, it.title, "${it.repo}, ${it.reason}", it.at, false, it.thread) { NotificationSheet(it.thread, forge) } }
    GitHubList.RUNS -> runs.map {
        GitHubEntry("run ${it.run}", runIcon(it.status), it.title, "${it.name}, ${it.status}, ${it.repo}", it.at, it.status == "failing") { RunSheet(it.run) }
    }
}

fun GitHub.everything(forge: Forge = githubForge): List<GitHubEntry> {
    val pulls = entries(GitHubList.PULLS, forge)
    val runs = entries(GitHubList.RUNS, forge)
    return entries(GitHubList.REVIEWS, forge) + pulls.filter { it.urgent } + entries(GitHubList.NOTIFICATIONS, forge) + pulls.filterNot { it.urgent } +
        runs.filter { it.urgent } + entries(GitHubList.ISSUES, forge) + runs.filterNot { it.urgent }
}

private fun Pull.entry(list: GitHubList, forge: Forge) = GitHubEntry(
    "${list.name} $url", list.icon, title,
    listOfNotNull("$repo #$number", if (draft) "Draft" else null, if (conflicts) "Conflicts" else null, checksText(checks), reviewText(review)).joinToString(", "),
    at, conflicts || checks == "failing" || review == "changes",
) { PullSheet(url, forge) }

fun checksText(checks: String) = when (checks) {
    "passing" -> "Checks pass"
    "failing" -> "Checks fail"
    "pending" -> "Checks running"
    else -> null
}

fun reviewText(review: String) = when (review) {
    "approved" -> "Approved"
    "changes" -> "Changes requested"
    "required" -> "Review needed"
    else -> null
}

fun Pull.mergeBlocker(forge: Forge = githubForge): String? = when {
    canMerge -> null
    draft -> "It is a draft."
    conflicts -> "It has conflicts."
    checks == "failing" -> "Its checks fail."
    checks == "pending" -> "Its checks are still running."
    review == "changes" -> "Changes were requested."
    review == "required" -> "It still needs a review."
    else -> "${forge.name} does not let you merge it now."
}

fun mergeLabel(method: String) = when (method) {
    "squash" -> "Hold to squash and merge"
    "rebase" -> "Hold to rebase and merge"
    else -> "Hold to merge with a merge commit"
}

fun runIcon(status: String) = when (status) {
    "passing" -> "check"
    "failing" -> "close"
    "running" -> "refresh"
    "queued", "waiting" -> "clock"
    else -> "info"
}

fun since(at: String, now: Long) = ago(now - Instant.parse(at).toEpochMilli())

private fun githubKey(label: String, icon: String, page: String, face: (GitHub) -> Face) =
    Ready("GitHub", label, icon, KeyAction.Link("https://github.com/$page"), topics = { listOf(github) }) {
        val github by link.topics.github.value.collectAsStateWithLifecycle()
        github?.takeIf { it.login.isNotEmpty() }?.let(face)
    }

val githubKeys = listOf(
    githubKey("Review requests", "bell", "pulls/review-requested") { Face(on = it.reviews.isNotEmpty(), note = "${it.reviews.size} waiting") },
    githubKey("My pull requests", "pull", "pulls") { state ->
        val failing = state.mine.count { it.checks == "failing" }
        Face(on = failing > 0, note = if (failing > 0) "$failing failing" else "${state.mine.size} open")
    },
    githubKey("GitHub notifications", "message", "notifications") { Face(on = it.notifications.isNotEmpty(), note = "${it.notifications.size} unread") },
    githubKey("Assigned issues", "info", "issues/assigned") { Face(note = "${it.issues.size} open") },
)

@Composable
fun GitHubRow(entry: GitHubEntry, now: Long, modifier: Modifier = Modifier, trailing: @Composable () -> Unit = {}) = Row(
    modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
) {
    val palette = LocalPalette.current
    val sheets = LocalSheets.current
    Row(
        Modifier.weight(1f).heightIn(min = 48.dp).clip(ControlShape).clickable(role = Role.Button, onClick = rememberPress { sheets.open(entry.sheet()) }),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        Glyph(entry.icon, tint = if (entry.urgent) palette.danger else palette.muted)
        Column(Modifier.weight(1f)) {
            Line(entry.title, style = Type.strong)
            Line(entry.detail, style = Type.small, color = palette.muted)
        }
        Line(since(entry.at, now), style = Type.small, color = palette.muted)
    }
    trailing()
}

@Composable
fun GitHubWidget(tile: Tile, forge: Forge = githubForge) {
    val github by forge.topic(LocalSlate.current.link.topics).value.collectAsStateWithLifecycle()
    val sheets = LocalSheets.current
    val now = rememberTick(60_000)
    val palette = LocalPalette.current
    Card(title = forge.name, detail = GitHubSheet(forge)) {
        val known = github ?: return@Card Hint("Reading ${forge.name}. This takes a few seconds")
        if (known.state == "off") return@Card Hint("Add your ${forge.name} server in Slate on the PC, under Mods")
        if (known.login.isEmpty()) return@Card Hint(known.error ?: "Reading ${forge.name}. This takes a few seconds")
        val chosen = forge.lists.firstOrNull { it.name == tile[GITHUB_LIST] }
        val rows = remember(known, chosen, forge) { chosen?.let { known.entries(it, forge) } ?: known.everything(forge) }
        Column(Modifier.fillMaxSize(), Arrangement.spacedBy(6.dp)) {
            if (tile.shows(GITHUB_COUNTS)) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp)) {
                listOf(
                    Triple(GitHubList.REVIEWS, "to review", known.reviews.size),
                    Triple(GitHubList.PULLS, "open", known.mine.size),
                    Triple(GitHubList.NOTIFICATIONS, "unread", known.notifications.size),
                    Triple(GitHubList.RUNS, "failed", known.runs.count { it.status == "failing" }),
                ).filter { it.first in forge.lists }.forEach { (list, word, count) ->
                    Column(
                        Modifier.weight(1f).heightIn(min = 48.dp).clip(ControlShape).clickable(role = Role.Button, onClickLabel = list.title, onClick = rememberPress { sheets.open(GitHubListSheet(list, forge)) }),
                        Arrangement.Center,
                        Alignment.CenterHorizontally,
                    ) {
                        Line("$count", style = Type.title, color = if (count == 0) palette.muted else if (list == GitHubList.RUNS) palette.danger else palette.ink)
                        Line(word, style = Type.small, color = palette.muted)
                    }
                }
            }
            known.error?.let { Line(it, style = Type.small, color = palette.danger) }
            if (rows.isEmpty()) return@Card Hint("Nothing waiting")
            LazyColumn(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                items(rows, { it.key }) { GitHubRow(it, now) }
            }
        }
    }
}
