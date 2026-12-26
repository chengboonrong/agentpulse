package io.github.chengboonrong.agentpulse

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlin.math.roundToInt

/**
 * The widget.json contract (version 1, crates/agentpulse-app/src/widget_export.rs), as a
 * Mac's `state` carries it: the parts the app shows (macos/Shared/Payload.swift).
 */
@Serializable
data class WidgetPayload(
    val version: Int,
    @SerialName("generated_at_ms") val generatedAtMs: Long,
    val stopped: Boolean,
    val agents: Agents,
    val today: Today,
    @SerialName("output_rate") val outputRate: String,
    val cat: Cat,
    val sessions: List<Session>,
    val limits: List<Limit> = emptyList(),
) {
    @Serializable
    data class Limit(
        val label: String,
        @SerialName("used_percent") val usedPercent: Double,
        @SerialName("resets_at_ms") val resetsAtMs: Long? = null,
        @SerialName("as_of_ms") val asOfMs: Long,
    ) {
        fun remaining(now: Long): Int? =
            if (resetsAtMs != null && resetsAtMs < now) null
            else 100 - usedPercent.coerceIn(0.0, 100.0).roundToInt()
    }

    @Serializable
    data class Agents(val active: Int, val waiting: Int, val idle: Int) {
        fun headline(resources: android.content.res.Resources): String {
            val n = active + waiting + idle
            return if (n == 0) resources.getString(R.string.no_agents)
            else resources.getQuantityString(R.plurals.agent_count, n, n)
        }
    }

    @Serializable
    data class Today(
        val tokens: String,
        val cost: String,
        @SerialName("cost_note") val costNote: String,
        val unpriced: Int,
    )

    @Serializable
    data class Cat(
        val state: String,
        val width: Int,
        val height: Int,
        val rows: List<String>,
        /** Sprite char to RGBA 0..255. */
        val palette: Map<String, List<Int>>,
        val runner: String? = null,
        val frames: List<List<String>>? = null,
        @SerialName("frame_ms") val frameMs: Int? = null,
    ) {
        val animationDurationMs: Int?
            get() {
                val count = frames?.size ?: return null
                val duration = (frameMs ?: return null).toLong() * count
                return duration.takeIf { state == "sprinting" && count > 1 && it in 1..Int.MAX_VALUE }?.toInt()
            }
    }

    @Serializable
    data class Session(
        val project: String,
        val status: String,
        val model: String,
        @SerialName("started_at_ms") val startedAtMs: Long? = null,
        val tokens: String,
        val cost: String,
    ) {
        /** Payloads carry no session id; a session keeps its project and start between updates. */
        val key get() = "$project ${startedAtMs ?: 0}"
    }

    companion object {
        private val json = Json { ignoreUnknownKeys = true }

        /** Version 1 only; null for anything else or anything undecodable. */
        fun decode(text: String?): WidgetPayload? = text?.let {
            runCatching { json.decodeFromString(serializer(), it) }.getOrNull()?.takeIf { p -> p.version == 1 }
        }
    }
}

/** Translate display fields of the version 1 Mac payload; identifiers stay on the wire. */
fun WidgetPayload.Today.localizedCostNote(resources: android.content.res.Resources): String = when {
    costNote.isEmpty() -> ""
    costNote == "Estimated from list prices." -> resources.getString(R.string.price_fixture)
    costNote == "no price for today's models" -> resources.getString(R.string.price_none)
    else -> resources.getString(R.string.price_estimate)
}

fun WidgetPayload.localizedOutputRate(resources: android.content.res.Resources): String =
    LocaleFormat.outputRate(outputRate, resources)

internal sealed interface LimitWindow {
    data object Weekly : LimitWindow
    data object Daily : LimitWindow
    data object Plan : LimitWindow
    data class Days(val count: Int) : LimitWindow
    data class Hours(val count: Int) : LimitWindow
    data class Minutes(val count: Int) : LimitWindow
}

internal fun parseLimitLabel(label: String): Pair<String, LimitWindow>? {
    val separator = label.lastIndexOf(' ')
    if (separator <= 0 || separator == label.lastIndex) return null
    val provider = label.substring(0, separator)
    val window = when (val raw = label.substring(separator + 1)) {
        "weekly" -> LimitWindow.Weekly
        "daily" -> LimitWindow.Daily
        "plan" -> LimitWindow.Plan
        else -> {
            val count = raw.dropLast(1).toIntOrNull()?.takeIf { it >= 0 } ?: return null
            when (raw.last()) {
                'd' -> LimitWindow.Days(count)
                'h' -> LimitWindow.Hours(count)
                'm' -> LimitWindow.Minutes(count)
                else -> return null
            }
        }
    }
    return provider to window
}

fun WidgetPayload.Limit.localizedLabel(resources: android.content.res.Resources): String {
    val (provider, window) = parseLimitLabel(label) ?: return label
    return when (window) {
        LimitWindow.Weekly -> resources.getString(R.string.limit_weekly, provider)
        LimitWindow.Daily -> resources.getString(R.string.limit_daily, provider)
        LimitWindow.Plan -> resources.getString(R.string.limit_plan, provider)
        is LimitWindow.Days -> resources.getString(R.string.limit_days, provider, window.count)
        is LimitWindow.Hours -> resources.getString(R.string.limit_hours, provider, window.count)
        is LimitWindow.Minutes -> resources.getString(R.string.limit_minutes, provider, window.count)
    }
}

fun WidgetPayload.Cat.description(resources: android.content.res.Resources) = resources.getString(when (state) {
    "sleeping" -> R.string.cat_sleeping
    "sitting" -> R.string.cat_sitting
    "looking_around" -> R.string.cat_looking_around
    "running" -> R.string.cat_running
    "sprinting" -> when (runner) {
        "dog" -> R.string.runner_dog
        "rabbit" -> R.string.runner_rabbit
        "bicycle" -> R.string.runner_bicycle
        "motorbike" -> R.string.runner_motorbike
        else -> R.string.cat_sprinting
    }
    else -> R.string.cat_unknown
})
