package com.projectgraphite.slate.link

import com.projectgraphite.slate.board.Kind
import kotlinx.serialization.Serializable

@Serializable
data class MailFolder(val name: String, val unread: Int = 0)

@Serializable
data class MailLine(val uid: Long, val folder: String, val from: String = "", val subject: String = "", val at: String? = null)

@Serializable
data class MailAccount(
    val id: String,
    val name: String = "Mail",
    val unread: Int = 0,
    val previews: Boolean = false,
    val error: String? = null,
    val folders: List<MailFolder> = emptyList(),
    val newest: List<MailLine> = emptyList(),
)

@Serializable
data class Mail(val state: String = "", val accounts: List<MailAccount> = emptyList())

@Serializable
data class MailText(val text: String = "", val files: List<String> = emptyList(), val to: String = "")

@Serializable
data class SlackItem(val channel: String, val ts: String, val thread: String? = null, val from: String = "", val where: String? = null, val text: String? = null, val at: String? = null)

@Serializable
data class SlackCan(val reply: Boolean = false, val mark: Boolean = false, val status: Boolean = false, val dnd: Boolean = false)

@Serializable
data class Slack(
    val state: String = "",
    val error: String? = null,
    val team: String = "",
    val items: List<SlackItem> = emptyList(),
    val can: SlackCan = SlackCan(),
    val status: String? = null,
    val quietUntil: String? = null,
)

@Serializable
data class TrelloCard(
    val id: String,
    val name: String = "",
    val due: String? = null,
    val done: Boolean = false,
    val board: String = "",
    val boardId: String = "",
    val list: String? = null,
    val labels: List<String> = emptyList(),
    val url: String = "",
    val items: Int = 0,
    val ticked: Int = 0,
)

@Serializable
data class TrelloList(val id: String, val name: String = "")

@Serializable
data class TrelloBoard(val id: String, val name: String = "", val lists: List<TrelloList> = emptyList())

@Serializable
data class Trello(val state: String = "", val error: String? = null, val cards: List<TrelloCard> = emptyList(), val boards: List<TrelloBoard> = emptyList())

@Serializable
data class CheckItem(val id: String, val name: String = "", val done: Boolean = false)

@Serializable
data class Checklist(val name: String = "", val items: List<CheckItem> = emptyList())

@Serializable
data class TrelloDetail(val text: String = "", val checklists: List<Checklist> = emptyList())

@Serializable
data class StarRepo(val repo: String, val stars: Long = 0, val day: Long? = null, val week: Long? = null, val line: List<Long> = emptyList(), val error: String? = null)

@Serializable
data class Stars(val state: String = "", val repos: List<StarRepo> = emptyList())

@Serializable
data class SteamFriend(
    val id: String,
    val name: String = "",
    val state: Int = 0,
    val game: String? = null,
    val picture: String? = null,
    val seen: String? = null,
    val join: Boolean = false,
    val tell: Boolean = false,
)

@Serializable
data class SteamEvent(val id: String, val name: String = "", val kind: String = "", val game: String? = null, val at: String)

@Serializable
data class Steam(
    val state: String = "",
    val error: String? = null,
    val total: Int = 0,
    val online: Int = 0,
    val friends: List<SteamFriend> = emptyList(),
    val activity: List<SteamEvent> = emptyList(),
)

@Serializable
data class SteamGame(val name: String = "", val minutes: Int = 0)

@Serializable
data class WorkflowInput(val key: String, val value: String = "")

@Serializable
data class Workflow(
    val id: String,
    val name: String = "Workflow",
    val repo: String = "",
    val inputs: List<WorkflowInput> = emptyList(),
    val run: WorkflowRun? = null,
    val error: String? = null,
)

@Serializable
data class Workflows(val list: List<Workflow> = emptyList())

class PeopleTopics : TopicFamily() {
    val mail = Topic("mail", Mail.serializer())
    val slack = Topic("slack", Slack.serializer())
    val trello = Topic("trello", Trello.serializer())
    val gitea = Topic("gitea", GitHub.serializer())
    val stars = Topic("stars", Stars.serializer())
    val steam = Topic("steam", Steam.serializer())
    val workflows = Topic("workflows", Workflows.serializer())

    override val all = listOf(mail, slack, trello, gitea, stars, steam, workflows)
    override val shownBy = mapOf<Kind, List<Topic<*>>>(
        Kind.MAIL to listOf(mail),
        Kind.SLACK to listOf(slack),
        Kind.TRELLO to listOf(trello),
        Kind.GITEA to listOf(gitea),
        Kind.STARS to listOf(stars),
        Kind.FRIENDS to listOf(steam),
    )
    override val pace = mapOf<Topic<*>, Int>(mail to 120_000, slack to 60_000, trello to 60_000, gitea to 60_000, stars to 1_800_000, steam to 60_000, workflows to 10_000)
}
