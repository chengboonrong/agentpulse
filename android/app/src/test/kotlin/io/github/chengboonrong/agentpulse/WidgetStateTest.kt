package io.github.chengboonrong.agentpulse

import io.github.chengboonrong.agentpulse.link.Pairing
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs

class WidgetStateTest {
    private val now = 1_800_000_000_000L
    private val mac = Pairing("id", "https://relay.example", "Studio", "key")

    private fun state(generatedAtMs: Long, stopped: Boolean = false, version: Int = 1) = """
        {"version":$version,"generated_at_ms":$generatedAtMs,"stopped":$stopped,
         "agents":{"active":1,"waiting":0,"idle":0},
         "today":{"tokens":"1.2M","cost":"$3.40","cost_note":"","unpriced":0},
         "output_rate":"0","cat":{"state":"idle","width":1,"height":1,"rows":["a"],"palette":{}},
         "sessions":[],"extra":true}
    """

    @Test
    fun showsOnlyUnexpiredBalancesAndReadsOlderMacs() {
        assertEquals(emptyList(), requireNotNull(WidgetPayload.decode(state(now))).limits)
        val snapshot = state(now).replace(
            "\"extra\":true",
            """"limits":[{"label":"Codex 5h","used_percent":62.5,"resets_at_ms":$now,"as_of_ms":1}]""",
        )
        val limit = requireNotNull(WidgetPayload.decode(snapshot)).limits.single()
        assertEquals(37, limit.remaining(now - 1))
        assertEquals(null, limit.remaining(now + 1))
        assertEquals(0, limit.copy(usedPercent = 101.0, resetsAtMs = null).remaining(now))
        assertEquals(100, limit.copy(usedPercent = -1.0, resetsAtMs = null).remaining(now))
    }

    @Test
    fun followsTheFirstMacsStoredState() {
        assertEquals(WidgetState.Unpaired, WidgetState.of(null, now))
        assertEquals(WidgetState.Waiting("Studio"), WidgetState.of(mac, now))
        assertEquals(WidgetState.NotRunning, WidgetState.of(mac.copy(lastState = "not json"), now))
        assertEquals(WidgetState.NotRunning, WidgetState.of(mac.copy(lastState = state(now, version = 2)), now))
        assertEquals(WidgetState.NotRunning, WidgetState.of(mac.copy(lastState = state(now, stopped = true)), now))
        val live = WidgetState.of(mac.copy(lastState = state(now - WidgetState.AGE_LIMIT_MS)), now)
        assertIs<WidgetState.Live>(live)
        assertEquals("$3.40", live.payload.today.cost)
        assertEquals(null, live.payload.cat.animationDurationMs)
        val old = now - WidgetState.AGE_LIMIT_MS - 1
        assertEquals(WidgetState.Stale(old), WidgetState.of(mac.copy(lastState = state(old)), now))
    }

    @Test
    fun decodesAnOptionalSprintLoopAlongsideTheWidgetStill() {
        val sprint = state(now).replace(
            "\"state\":\"idle\",\"width\":1",
            "\"state\":\"sprinting\",\"runner\":\"rabbit\",\"frames\":[[\"a\"],[\"b\"]],\"frame_ms\":50,\"width\":1",
        )
        val cat = requireNotNull(WidgetPayload.decode(sprint)).cat
        assertEquals("rabbit", cat.runner)
        assertEquals(listOf("a"), cat.rows)
        assertEquals(listOf(listOf("a"), listOf("b")), cat.frames)
        assertEquals(100, cat.animationDurationMs)
        assertEquals(null, cat.copy(frameMs = 0).animationDurationMs)
        assertEquals(null, cat.copy(state = "running").animationDurationMs)
    }
}
