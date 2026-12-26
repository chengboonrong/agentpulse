@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3AdaptiveApi::class, ExperimentalLayoutApi::class)

package io.github.chengboonrong.agentpulse

import android.text.format.DateFormat
import android.text.format.DateUtils
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.adaptive.ExperimentalMaterial3AdaptiveApi
import androidx.compose.material3.adaptive.currentWindowAdaptiveInfoV2
import androidx.compose.material3.adaptive.layout.AnimatedPane
import androidx.compose.material3.adaptive.layout.ListDetailPaneScaffoldRole
import androidx.compose.material3.adaptive.layout.PaneAdaptedValue
import androidx.compose.material3.adaptive.layout.ThreePaneScaffoldDestinationItem
import androidx.compose.material3.adaptive.layout.calculatePaneScaffoldDirective
import androidx.compose.material3.adaptive.navigation.NavigableListDetailPaneScaffold
import androidx.compose.material3.adaptive.navigation.rememberListDetailPaneScaffoldNavigator
import androidx.compose.ui.res.stringResource
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.chengboonrong.agentpulse.link.Pairing
import java.util.Date
import java.util.Locale
import kotlin.math.floor
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * The navigator's keys: a Mac's pairing id (its pane), or the id and a session's key on
 * two lines (the session's pane).
 */
object Nav {
    fun session(mac: String, session: String) = "$mac\n$session"
    fun mac(key: String?) = key?.substringBefore('\n')
    fun session(key: String?) = key?.substringAfter('\n', "")?.ifEmpty { null }
}

/**
 * Compact width: the Macs, then a Mac, then a session, one at a time. From 600 dp (tablets,
 * unfolded foldables, phones in landscape) two panes, from 1200 dp three: the Macs, the
 * selected Mac (the first until one is chosen) and the selected session.
 */
@Composable
fun AppScreen(model: AppModel) {
    model.pairRequest?.let {
        PairScreen(model, it)
        return
    }
    if (model.loadError != null || model.pairings.isEmpty()) {
        MacsPane(model, selected = null, onPick = {})
        return
    }
    key(model.generation) { Panes(model) }
}

@Composable
private fun Panes(model: AppModel) {
    val width = LocalConfiguration.current.screenWidthDp
    val directive = calculatePaneScaffoldDirective(currentWindowAdaptiveInfoV2()).copy(
        maxHorizontalPartitions = if (width >= 1200) 3 else if (width >= 600) 2 else 1,
    )
    // `show` is set only before the panes appear (a fixture, or a Mac just paired), so it seeds
    // the history: navigating once composed left one pane showing the list.
    val show = remember { model.show }
    val navigator = rememberListDetailPaneScaffoldNavigator(
        scaffoldDirective = directive,
        initialDestinationHistory = listOfNotNull(
            ThreePaneScaffoldDestinationItem<String>(ListDetailPaneScaffoldRole.List),
            show?.let { ThreePaneScaffoldDestinationItem(ListDetailPaneScaffoldRole.Detail, Nav.mac(it)) },
            show?.takeIf { Nav.session(it) != null }?.let { ThreePaneScaffoldDestinationItem(ListDetailPaneScaffoldRole.Extra, it) },
        ),
    )
    LaunchedEffect(Unit) { model.show = null }
    val scope = rememberCoroutineScope()
    val current = navigator.currentDestination?.contentKey
    val mac = Nav.mac(current)?.takeIf { model.pairing(it) != null } ?: model.pairings.first().id
    val session = Nav.session(current)
    fun hidden(role: androidx.compose.material3.adaptive.layout.ThreePaneScaffoldRole) =
        navigator.scaffoldValue[role] == PaneAdaptedValue.Hidden
    val back: () -> Unit = { scope.launch { navigator.navigateBack() } }

    NavigableListDetailPaneScaffold(
        navigator = navigator,
        // The gaps between panes, else the window's (light) background.
        modifier = Modifier.background(tokens.ground),
        listPane = {
            AnimatedPane {
                MacsPane(
                    model, selected = if (hidden(ListDetailPaneScaffoldRole.Detail)) null else mac,
                    onPick = { scope.launch { navigator.navigateTo(ListDetailPaneScaffoldRole.Detail, it) } },
                )
            }
        },
        detailPane = {
            AnimatedPane {
                MacPane(
                    model, mac, selected = if (hidden(ListDetailPaneScaffoldRole.Extra)) null else session,
                    back = if (hidden(ListDetailPaneScaffoldRole.List)) back else null,
                    onPick = {
                        scope.launch {
                            // Through the Mac, so two panes show the Mac and the session, not the Macs.
                            if (navigator.currentDestination?.pane != ListDetailPaneScaffoldRole.Detail) {
                                navigator.navigateTo(ListDetailPaneScaffoldRole.Detail, mac)
                            }
                            navigator.navigateTo(ListDetailPaneScaffoldRole.Extra, Nav.session(mac, it))
                        }
                    },
                )
            }
        },
        extraPane = {
            AnimatedPane {
                SessionPane(model, mac, session, back = if (hidden(ListDetailPaneScaffoldRole.Detail)) back else null)
            }
        },
    )
}

// MARK: The Macs

@Composable
fun MacsPane(model: AppModel, selected: String?, onPick: (String) -> Unit) {
    val t = tokens
    val pair = { model.pairRequest = PairRequest() }
    Scaffold(containerColor = t.ground) { padding ->
        val error = model.loadError
        LazyColumn(Modifier.padding(padding), contentPadding = PaddingValues(bottom = 24.dp)) {
            item {
                Header(
                    stringResource(R.string.macs),
                    subtitle = if (error == null && model.pairings.isEmpty()) stringResource(R.string.no_macs) else null,
                ) {
                    if (model.pairings.isNotEmpty()) RoundButton(Icons.Filled.Add, stringResource(R.string.pair_mac), pair)
                }
            }
            if (model.removalFailed) item { Notice(stringResource(R.string.removal_error), Modifier.padding(top = 14.dp)) }
            else if (model.removalPending) item {
                Footer(stringResource(R.string.removal_pending), Modifier.padding(horizontal = 20.dp, vertical = 14.dp))
            }
            when {
                error != null -> item { Message(stringResource(R.string.cant_read), error, Modifier.padding(top = 32.dp)) }
                model.pairings.isEmpty() -> item {
                    Column {
                        SkyBand(Modifier.padding(top = 18.dp)) {
                            CatView(silhouette(), Modifier.width(188.dp).height(120.dp).rise(0, 6.dp), animates = false)
                            Bubble(stringResource(R.string.setup), Modifier.rise(1, 0.dp, scaleFrom = 0.96f))
                        }
                        Box(
                            Modifier
                                .padding(start = 20.dp, end = 20.dp, top = 22.dp)
                                .fillMaxWidth()
                                .heightIn(min = 48.dp)
                                .pressable(RoundedCornerShape(24.dp), pair)
                                .background(t.ink)
                                .padding(horizontal = 16.dp, vertical = 12.dp),
                            contentAlignment = Alignment.Center,
                        ) { Text(stringResource(R.string.pair_mac), style = Type.button, color = t.card, textAlign = TextAlign.Center) }
                    }
                }
                else -> itemsIndexed(model.pairings, key = { _, p -> p.id }) { i, p ->
                    MacRow(
                        p, model.problems[p.id], p.id in model.direct, p.id in model.stateTransportFailed, p.id in model.removedPairings,
                        selected = p.id == selected, order = i, onClick = { onPick(p.id) },
                        modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = if (i == 0) 16.dp else 14.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun MacRow(pairing: Pairing, problem: String?, direct: Boolean, failed: Boolean, removed: Boolean, selected: Boolean, order: Int, onClick: () -> Unit, modifier: Modifier) {
    val t = tokens
    val payload = WidgetPayload.decode(pairing.lastState)
    val now by rememberNow(30_000)
    val freshness = payload?.let { snapshotFreshness(it.generatedAtMs, now, failed, direct, removed) }
    Row(
        modifier
            .fillMaxWidth()
            .rise(order)
            .pressable(CardShape, onClick)
            .card(selected)
            .padding(horizontal = 16.dp, vertical = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(64.dp).clip(RoundedCornerShape(16.dp)).background(skyBrush(t)).padding(6.dp)) {
            CatView(
                payload?.cat ?: silhouette(), Modifier.fillMaxSize(),
                // Still in the list, as on iPhone; the Mac's pane animates.
                animates = false,
            )
        }
        Column(Modifier.weight(1f).padding(start = 14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(pairing.macName, style = Type.section, color = t.ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (payload != null) {
                if (freshness != SnapshotFreshness.Fresh) {
                    Footer(stringResource(R.string.last_known))
                    if (!removed && freshness != null) snapshotMessage(freshness, pairing.macName, payload.generatedAtMs, now)?.let { Footer(it) }
                }
                CompactPills(payload.agents)
            }
            val at = pairing.lastStateAtMs
            Footer(
                when {
                    problem != null -> problem
                    at != null && now - at < 60_000 -> stringResource(if (direct) R.string.updated_now_direct else R.string.updated_now)
                    at != null -> stringResource(if (direct) R.string.updated_direct else R.string.updated, DateUtils.getRelativeTimeSpanString(at, now, DateUtils.MINUTE_IN_MILLIS))
                    else -> stringResource(R.string.waiting_mac)
                },
            )
        }
    }
}

/** Dot and count only; each read out as "2 working". */
@Composable
private fun CompactPills(agents: WidgetPayload.Agents) {
    val t = tokens
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        listOf(
            Triple(t.needs, agents.waiting, if (agents.waiting == 1) R.string.needs_count else R.string.need_count),
            Triple(t.working, agents.active, R.string.working_count),
            Triple(t.idle, agents.idle, R.string.idle_count),
        ).forEach { (color, n, description) ->
            val said = stringResource(description, n)
            StatusPill(color, null, n, Modifier.clearAndSetSemantics { contentDescription = said }, compact = true)
        }
    }
}

// MARK: A Mac

@Composable
private fun MacPane(model: AppModel, id: String, selected: String?, back: (() -> Unit)?, onPick: (String) -> Unit) {
    val t = tokens
    val pairing = model.pairing(id)
    var confirming by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val resources = LocalResources.current
    val now by rememberNow(30_000)
    Scaffold(containerColor = t.ground) { padding ->
        if (pairing == null) {
            Column(Modifier.padding(padding)) {
                Header(stringResource(R.string.removed), back = back)
                Message(stringResource(R.string.removed), "", Modifier.weight(1f))
            }
            return@Scaffold
        }
        val payload = WidgetPayload.decode(pairing.lastState)
        LazyColumn(Modifier.padding(padding), contentPadding = PaddingValues(bottom = 24.dp)) {
            item {
                Header(
                    pairing.macName,
                    subtitle = payload?.let {
                        it.agents.headline(resources) + " · " + resources.getString(
                            if (id in model.direct) R.string.as_of_direct else R.string.as_of_relay,
                            DateFormat.getTimeFormat(context).format(Date(it.generatedAtMs)),
                        )
                    },
                    back = back,
                )
            }
            model.problems[id]?.let { problem -> item { Notice(problem, Modifier.padding(top = 14.dp)) } }
            if (payload == null) {
                item { Notice(stringResource(R.string.first_update), Modifier.padding(top = 14.dp)) }
            } else {
                val freshness = snapshotFreshness(payload.generatedAtMs, now, id in model.stateTransportFailed, id in model.direct, id in model.removedPairings)
                if (freshness != SnapshotFreshness.Fresh && id !in model.removedPairings) {
                    item { snapshotMessage(freshness, pairing.macName, payload.generatedAtMs, now)?.let { Notice(it, Modifier.padding(top = 14.dp)) } }
                }
                item {
                    val said = bubble(payload, resources)
                    SkyBand(Modifier.padding(top = 18.dp), compact = true) {
                        CatView(
                            payload.cat, Modifier.width(188.dp).height(96.dp).rise(0, 6.dp),
                            animates = freshness == SnapshotFreshness.Fresh && !payload.stopped,
                        )
                        Bubble(
                            said, Modifier.rise(4, 0.dp, scaleFrom = 0.96f),
                            prefix = if (freshness == SnapshotFreshness.Fresh) null else stringResource(R.string.last_known),
                        )
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally),
                            verticalArrangement = Arrangement.spacedBy(9.dp),
                        ) {
                            StatusPill(t.needs, stringResource(R.string.needs_you), payload.agents.waiting, Modifier.rise(5, 6.dp), compact = true)
                            StatusPill(t.working, stringResource(R.string.working_title), payload.agents.active, Modifier.rise(6, 6.dp), compact = true)
                            StatusPill(t.idle, stringResource(R.string.idle_title), payload.agents.idle, Modifier.rise(7, 6.dp), compact = true)
                        }
                    }
                }
                item {
                    val formattedCost = LocaleFormat.cost(payload.today.cost)
                    val costDescription = if (payload.today.cost == "—") stringResource(R.string.cost_unavailable)
                    else stringResource(R.string.cost_estimate, formattedCost)
                    val formattedTokens = LocaleFormat.tokens(payload.today.tokens)
                    val formattedOutput = payload.localizedOutputRate(resources)
                    BoxWithConstraints(
                        Modifier
                            .padding(start = 20.dp, end = 20.dp, top = 22.dp)
                            .fillMaxWidth()
                            .rise(1)
                            .card()
                            .padding(horizontal = 20.dp, vertical = 18.dp),
                    ) {
                        val stacked = LocalDensity.current.fontScale > 1.15f || maxWidth < 260.dp
                        if (stacked) {
                            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                                Metric(stringResource(R.string.tokens), formattedTokens)
                                Metric(stringResource(R.string.est_cost), formattedCost, accessibilityDescription = costDescription)
                                Metric(stringResource(R.string.output), formattedOutput)
                            }
                        } else {
                            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                Metric(stringResource(R.string.tokens), formattedTokens, Modifier.weight(1f))
                                Metric(stringResource(R.string.est_cost), formattedCost, Modifier.weight(1f), accessibilityDescription = costDescription)
                                Metric(stringResource(R.string.output), formattedOutput, Modifier.weight(1f))
                            }
                        }
                    }
                }
                item { UsageBalance(payload.limits, now) }
                item {
                    FlowRow(
                        Modifier.padding(start = 20.dp, end = 20.dp, top = 22.dp, bottom = 2.dp).fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                        itemVerticalAlignment = Alignment.Bottom,
                    ) {
                        Text(stringResource(R.string.sessions), Modifier.padding(end = 12.dp), style = Type.section, color = t.ink)
                        Footer(stringResource(R.string.sessions_active, payload.agents.waiting + payload.agents.active, payload.agents.waiting + payload.agents.active + payload.agents.idle))
                    }
                }
                itemsIndexed(payload.sessions) { i, s ->
                    SessionRow(s, s.key == selected, order = i + 2, Modifier.padding(start = 20.dp, end = 20.dp, top = 14.dp)) { onPick(s.key) }
                }
                if (payload.today.costNote.isNotEmpty()) item {
                    Footer(
                        payload.today.localizedCostNote(resources),
                        Modifier.padding(start = 20.dp, end = 20.dp, top = 36.dp).fillMaxWidth(), textAlign = TextAlign.Center,
                    )
                }
            }
            item {
                Row(
                    Modifier
                        .padding(start = 20.dp, end = 20.dp, top = 22.dp)
                        .fillMaxWidth()
                        .heightIn(min = 48.dp)
                        .pressable(RoundedCornerShape(24.dp)) { confirming = true }
                        .background(t.removeBg)
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icons.Filled.Delete, contentDescription = null, Modifier.size(18.dp), tint = t.ink)
                    Text(stringResource(R.string.remove), Modifier.padding(start = 7.dp), style = Type.button, color = t.ink)
                }
            }
        }
        if (confirming) {
            AlertDialog(
                onDismissRequest = { confirming = false },
                title = { Text(stringResource(R.string.remove_mac, pairing.macName)) },
                text = { Text(stringResource(if (isTablet()) R.string.remove_tablet else R.string.remove_phone)) },
                confirmButton = {
                    TextButton(onClick = {
                        confirming = false
                        model.remove(pairing)
                    }) { Text(stringResource(R.string.remove), color = MaterialTheme.colorScheme.error) }
                },
                dismissButton = { TextButton(onClick = { confirming = false }) { Text(stringResource(R.string.cancel)) } },
            )
        }
    }
}

/** What the cat says, first match wins: someone waiting, agents working, all idle, none. */
private fun bubble(payload: WidgetPayload, r: android.content.res.Resources): String {
    val a = payload.agents
    return when {
        a.waiting > 0 -> payload.sessions.firstOrNull { it.status == "Waiting" }?.project?.let {
            if (a.waiting == 1) r.getString(R.string.bubble_waiting, it) else r.getString(R.string.bubble_waiting_more, it, a.waiting - 1)
        } ?: r.getString(if (a.waiting == 1) R.string.needs_count else R.string.need_count, a.waiting)
        a.active > 0 -> r.getQuantityString(R.plurals.bubble_working, a.active, a.active)
        a.idle > 0 -> r.getString(R.string.bubble_quiet)
        else -> r.getString(R.string.no_sessions)
    }
}

@Composable
private fun UsageBalance(limits: List<WidgetPayload.Limit>, now: Long) {
    val context = LocalContext.current
    val resources = LocalResources.current
    val t = tokens
    fun date(ms: Long) = DateUtils.formatDateTime(context, ms, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME)
    Column(
        Modifier.padding(start = 20.dp, end = 20.dp, top = 18.dp)
            .fillMaxWidth().card().padding(horizontal = 20.dp, vertical = 18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Text(stringResource(R.string.usage_balance), style = Type.section, color = t.ink)
        if (limits.isEmpty()) Footer(stringResource(R.string.no_plan_limits))
        for (limit in limits) {
            val remaining = limit.remaining(now)
            val label = limit.localizedLabel(resources)
            if (remaining == null) {
                Footer(stringResource(R.string.limit_expired, label))
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    FlowRow(
                        Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                        itemVerticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(label, Modifier.padding(end = 12.dp), style = Type.subtitle, color = t.ink)
                        Text(stringResource(R.string.limit_remaining, remaining), style = Type.bubble, color = t.ink)
                    }
                    limit.resetsAtMs?.let { Footer(stringResource(R.string.limit_reset, date(it))) }
                    if (now - limit.asOfMs > DateUtils.HOUR_IN_MILLIS) Footer(stringResource(R.string.as_of, date(limit.asOfMs)))
                }
            }
        }
    }
}

@Composable
private fun Metric(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
    accessibilityDescription: String? = null,
) {
    val t = tokens
    val semanticsModifier = if (accessibilityDescription != null) {
        modifier.clearAndSetSemantics { contentDescription = accessibilityDescription }
    } else {
        modifier
    }
    Column(semanticsModifier) {
        Text(label, style = Type.label, color = t.muted, maxLines = 2, overflow = TextOverflow.Ellipsis)
        BasicText(
            value, Modifier.padding(top = 5.dp), style = Type.metric.copy(color = t.ink), maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            autoSize = TextAutoSize.StepBased(minFontSize = 11.sp, maxFontSize = 25.sp),
        )
    }
}

@Composable
private fun SessionRow(s: WidgetPayload.Session, selected: Boolean, order: Int, modifier: Modifier, onClick: () -> Unit) {
    val t = tokens
    val resources = LocalResources.current
    val (dot, status) = sessionStatus(s.status, resources)
    val now by rememberNow(1000)
    Column(
        modifier
            .fillMaxWidth()
            .rise(order)
            .pressable(CardShape, onClick)
            .card(selected)
            .padding(horizontal = 20.dp, vertical = 18.dp),
    ) {
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            StatusPill(dot, status, null, horizontal = 12.dp, vertical = 8.dp)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Badge(s)
                Text(
                    s.project, Modifier.padding(start = 7.dp), style = Type.section, color = t.ink,
                    maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        // Wraps rather than clips at large font sizes.
        FlowRow(Modifier.padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(18.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(stringResource(R.string.session_tokens, LocaleFormat.tokens(s.tokens)), style = Type.note, color = t.muted, maxLines = 1)
            Text(estimate(s.cost), style = Type.note, color = t.muted, maxLines = 1)
            s.startedAtMs?.let { Text(elapsed(now - it), style = Type.note, color = t.muted, maxLines = 1) }
        }
    }
}

/** The project's first letter on its model's tint; read out as the model. Grows with the font. */
@Composable
private fun Badge(s: WidgetPayload.Session) {
    Box(
        Modifier
            .defaultMinSize(18.dp, 18.dp)
            .background(badgeTint(s.model), RoundedCornerShape(5.dp))
            .clearAndSetSemantics { contentDescription = s.model }
            .padding(horizontal = 4.dp, vertical = 3.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(s.project.take(1).uppercase(), style = Type.badge, color = BadgeInk)
    }
}

/** "$4.10 est.", or the payload's bare "—" when there is no price. */
@Composable
private fun estimate(cost: String) = if (cost == "—") cost else stringResource(R.string.session_cost, LocaleFormat.cost(cost))

// MARK: A session

@Composable
private fun SessionPane(model: AppModel, mac: String, key: String?, back: (() -> Unit)?) {
    val t = tokens
    val payload = WidgetPayload.decode(model.pairing(mac)?.lastState)
    val s = payload?.sessions?.firstOrNull { it.key == key }
    Scaffold(containerColor = t.ground) { padding ->
        if (s == null) {
            Column(Modifier.padding(padding)) {
                Header("", back = back)
                Message(stringResource(if (key == null) R.string.no_selected else R.string.session_ended), "", Modifier.weight(1f))
            }
            return@Scaffold
        }
        val resources = LocalResources.current
        val (dot, status) = sessionStatus(s.status, resources)
        val now by rememberNow(1000)
        val context = LocalContext.current
        LazyColumn(Modifier.padding(padding), contentPadding = PaddingValues(bottom = 24.dp)) {
            item { Header(s.project, back = back) }
            item {
                Column(Modifier.padding(start = 20.dp, end = 20.dp, top = 18.dp).fillMaxWidth().rise(0).card().padding(horizontal = 20.dp, vertical = 6.dp)) {
                    Field(stringResource(R.string.status)) { StatusPill(dot, status, null, horizontal = 12.dp, vertical = 8.dp) }
                    Field(stringResource(R.string.model), s.model)
                    s.startedAtMs?.let { Field(stringResource(R.string.running_for), elapsed(now - it)) }
                    val formattedCost = LocaleFormat.cost(s.cost)
                    val costDescription = if (s.cost == "—") stringResource(R.string.cost_unavailable)
                    else stringResource(R.string.cost_estimate, formattedCost)
                    Field(stringResource(R.string.tokens), LocaleFormat.tokens(s.tokens))
                    Field(stringResource(R.string.cost), estimate(s.cost), last = true, accessibilityDescription = costDescription)
                }
            }
            item {
                Footer(
                    resources.getString(R.string.as_of, DateFormat.getTimeFormat(context).format(Date(payload.generatedAtMs))),
                    Modifier.padding(start = 20.dp, end = 20.dp, top = 12.dp),
                )
            }
        }
    }
}

@Composable
private fun Field(
    label: String,
    value: String,
    last: Boolean = false,
    accessibilityDescription: String? = null,
) = Field(label, last, accessibilityDescription) {
    Text(
        value,
        style = Type.section.copy(fontFeatureSettings = "tnum"),
        color = tokens.ink,
        maxLines = 2,
        overflow = TextOverflow.Ellipsis,
    )
}

/** A row of the session card: muted label, value at the end, a hairline under all but the last. */
@Composable
private fun Field(
    label: String,
    last: Boolean = false,
    accessibilityDescription: String? = null,
    value: @Composable () -> Unit,
) {
    val t = tokens
    val base = Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(vertical = 10.dp)
    val semanticsModifier = if (accessibilityDescription != null) {
        base.clearAndSetSemantics { contentDescription = accessibilityDescription }
    } else {
        base
    }
    FlowRow(
        semanticsModifier,
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, Modifier.padding(end = 12.dp), style = Type.subtitle, color = t.muted)
        value()
    }
    if (!last) HorizontalDivider(color = t.border)
}

@Composable
private fun snapshotMessage(freshness: SnapshotFreshness, name: String, generatedAtMs: Long, now: Long): String? {
    val relative = DateUtils.getRelativeTimeSpanString(generatedAtMs, now, DateUtils.MINUTE_IN_MILLIS).toString()
    return when (freshness) {
        SnapshotFreshness.Fresh -> null
        SnapshotFreshness.MacQuiet -> stringResource(R.string.mac_quiet, name, relative)
        SnapshotFreshness.Unreachable -> stringResource(R.string.mac_unreachable, name, relative)
    }
}

// MARK: Parts

/** A centred title and muted text, for a pane with nothing else to show. */
@Composable
fun Message(title: String, text: String, modifier: Modifier = Modifier) {
    val t = tokens
    Column(
        modifier.fillMaxWidth().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(title, style = Type.section, color = t.ink, textAlign = TextAlign.Center)
        if (text.isNotEmpty()) Text(text, Modifier.padding(top = 8.dp), style = Type.subtitle, color = t.muted, textAlign = TextAlign.Center)
    }
}

/** The sleeping cat as a grey silhouette, for a Mac that hasn't sent its first update. */
@Composable
private fun silhouette(): WidgetPayload.Cat {
    val c = tokens.idle
    return remember(c) {
        WidgetPayload.Cat(
            state = "sleeping", width = 32, height = SLEEPING.size,
            rows = SLEEPING.map { row -> row.map { if (it == '.') '.' else 'g' }.joinToString("") },
            palette = mapOf("g" to listOf((c.red * 255).toInt(), (c.green * 255).toInt(), (c.blue * 255).toInt(), 255)),
        )
    }
}

/** The Mac's sleeping cat (crates/agentpulse-app's sprite), its outline only. */
private val SLEEPING = listOf(
    "......................o....o....", ".............o..oooooobo..obo...", "............osoosbbsbbbboobbo...",
    "...........oobsbbsbbsbbbbbbbbo..", "..........obbbbbbbbbbbbbbeebbo..", "..........obbbbbbbbbbbbbbbwwpo..",
    "..........obbbbbbbbbbbbbbbboo...", "..........obbbwwwbbbbwwwbbbo....", "...........osssbbwwwwbsssoo.....",
    "............ooosssssssooo.......", "...............ooooooo..........",
)

/** The Mac's cat sprite, scaled by whole pixels and centred (macos/Shared's CatView). */
@Composable
private fun CatView(cat: WidgetPayload.Cat, modifier: Modifier, animates: Boolean) {
    val description = cat.description(LocalResources.current)
    val frames = cat.frames
    val duration = cat.animationDurationMs
    val phase = if (animates && frames != null && duration != null) {
        key(cat.runner, duration) {
            rememberInfiniteTransition(label = "Sprint runner").animateFloat(
                initialValue = 0f,
                targetValue = frames.size.toFloat(),
                animationSpec = infiniteRepeatable(tween(duration, easing = LinearEasing)),
                label = "Sprint frame",
            )
        }
    } else null
    val rows by remember(phase, frames, cat.rows) {
        derivedStateOf {
            // Compose jumps to the target with motion disabled. That index selects the still.
            phase?.value?.toInt()?.let { frames?.getOrNull(it) } ?: cat.rows
        }
    }
    Box(modifier.semantics { contentDescription = description }) {
        Canvas(Modifier.fillMaxSize()) {
            val w = cat.width.coerceAtLeast(1).toFloat()
            val h = cat.height.coerceAtLeast(1).toFloat()
            val scale = floor(minOf(size.width / w, size.height / h)).coerceAtLeast(1f)
            val ox = floor((size.width - w * scale) / 2)
            val oy = floor((size.height - h * scale) / 2)
            rows.forEachIndexed { y, row ->
                row.forEachIndexed { x, ch ->
                    val c = cat.palette[ch.toString()]?.takeIf { it.size == 4 } ?: return@forEachIndexed
                    drawRect(
                        Color(c[0], c[1], c[2], c[3]),
                        topLeft = Offset(ox + x * scale, oy + y * scale), size = Size(scale, scale),
                    )
                }
            }
        }
    }
}

/** macos/Shared's widget palette. */
object Palette {
    val need = Color(0xFFD92D6A)
    val work = Color(0xFF2F6FE0)
    val idle = Color(0xFF6E737B)

    fun ribbon(status: String, resources: android.content.res.Resources) = when (status) {
        "Waiting" -> need to resources.getString(R.string.needs_lower)
        "Active" -> work to resources.getString(R.string.working_lower)
        "Completed" -> idle to resources.getString(R.string.completed_lower)
        "Failed" -> idle to resources.getString(R.string.failed_lower)
        else -> idle to resources.getString(R.string.idle_lower)
    }
}

/** The clock, ticking every [periodMs]. */
@Composable
fun rememberNow(periodMs: Long) = produceState(System.currentTimeMillis()) {
    while (true) {
        delay(periodMs)
        value = System.currentTimeMillis()
    }
}

/** 4:05 or 1:04:05. */
fun elapsed(ms: Long, locale: Locale = Locale.getDefault()): String {
    val s = (ms / 1000).coerceAtLeast(0)
    return if (s >= 3600) "%d:%02d:%02d".format(locale, s / 3600, s % 3600 / 60, s % 60)
    else "%d:%02d".format(locale, s / 60, s % 60)
}

@Composable
fun isTablet() = LocalConfiguration.current.smallestScreenWidthDp >= 600
