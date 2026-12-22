package com.projectgraphite.slate.link

import kotlinx.serialization.Serializable

@Serializable
data class PowerPlan(val what: String? = null, val at: Long = 0)

@Serializable
data class Front(val program: String = "", val title: String = "", val full: Boolean = false)

@Serializable
data class OpenProgram(val program: String, val title: String)

@Serializable
data class SavedPlace(val name: String, val latitude: Double, val longitude: Double, val temp: Double? = null, val code: Int? = null, val day: Boolean? = null)

@Serializable
data class Air(
    val index: Int? = null,
    val fine: Double? = null,
    val coarse: Double? = null,
    val no2: Double? = null,
    val o3: Double? = null,
    val so2: Double? = null,
    val co: Double? = null,
)
