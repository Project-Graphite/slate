package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class GitHub(
    val state: String = "",
    val error: String? = null,
    val login: String = "",
    val home: String = "",
    val reviews: List<Pull> = emptyList(),
    val mine: List<Pull> = emptyList(),
    val issues: List<Issue> = emptyList(),
    val notifications: List<GitHubNotice> = emptyList(),
    val runs: List<WorkflowRun> = emptyList(),
)

@Serializable
data class Pull(
    val repo: String,
    val number: Int,
    val title: String = "",
    val url: String = "",
    val author: String = "",
    val at: String,
    val head: String = "",
    val draft: Boolean = false,
    val checks: String = "none",
    val review: String = "none",
    val conflicts: Boolean = false,
    val canMerge: Boolean = false,
    val method: String = "merge",
)

@Serializable
data class Issue(val repo: String, val number: Int, val title: String = "", val url: String = "", val author: String = "", val at: String)

@Serializable
data class GitHubNotice(val thread: String, val repo: String = "", val title: String = "", val kind: String = "", val reason: String = "", val at: String, val url: String = "")

@Serializable
data class WorkflowRun(val repo: String, val run: Long, val name: String = "", val title: String = "", val branch: String = "", val status: String = "", val at: String, val url: String = "")
