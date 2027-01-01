package io.github.chengboonrong.agentpulse

import android.provider.Settings
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.Icon
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.ripple
import androidx.compose.ui.res.stringResource
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The colours shared with iOS and the Mac (scripts/check-repo.py compares them); dark follows the system. */
@Immutable
class Tokens(
    val ground: Color, val ink: Color, val muted: Color, val card: Color, val border: Color,
    val pill: Color, val chip: Color, val bubble: Color,
    val skyTop: Color, val skyMid: Color, val skyBot: Color, val skyBorder: Color,
    val needs: Color, val working: Color, val idle: Color, val removeBg: Color,
)

private val Light = Tokens(
    ground = Color(0xFFF0EEF3), ink = Color(0xFF171516), muted = Color(0xFF6B6970), card = Color(0xFFFAF8FA),
    border = Color(0xFFD7D5D8), pill = Color(0xFFF0F0E7), chip = Color(0xFFFAFAFA), bubble = Color(0xFFF1F0E9),
    skyTop = Color(0xFF75A9EF), skyMid = Color(0xFFC7E0F3), skyBot = Color(0xFFF4F2EC), skyBorder = Color(0xFFF5F3EC),
    needs = Color(0xFFF0B429), working = Color(0xFF2DA67A), idle = Color(0xFFA6A5A8), removeBg = Color(0xFFD7B8B5),
)

private val Dark = Tokens(
    ground = Color(0xFF121114), ink = Color(0xFFF3F1F5), muted = Color(0xFF9A979E), card = Color(0xFF1D1B20),
    border = Color(0xFF34313A), pill = Color(0xFF26242B), chip = Color(0xFF2E2B33), bubble = Color(0xFF26242B),
    skyTop = Color(0xFF22305E), skyMid = Color(0xFF3B3F70), skyBot = Color(0xFF1D1B20), skyBorder = Color(0xFF1D1B20),
    needs = Color(0xFFF0B429), working = Color(0xFF3CC08F), idle = Color(0xFF7E7C82), removeBg = Color(0xFF4A2F2E),
)

private val LocalTokens = staticCompositionLocalOf { Light }

val tokens: Tokens
    @Composable @ReadOnlyComposable get() = LocalTokens.current

/** The tokens, and Material's controls (buttons, fields, dialogs) in them. */
@Composable
fun PulseTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val t = if (dark) Dark else Light
    val scheme = (if (dark) darkColorScheme() else lightColorScheme()).copy(
        primary = t.ink, onPrimary = t.card, primaryContainer = t.pill, onPrimaryContainer = t.ink,
        secondary = t.ink, onSecondary = t.card, secondaryContainer = t.pill, onSecondaryContainer = t.ink,
        background = t.ground, onBackground = t.ink, surface = t.ground, onSurface = t.ink,
        surfaceVariant = t.card, onSurfaceVariant = t.muted, outline = t.border, outlineVariant = t.border,
        surfaceContainerLowest = t.card, surfaceContainerLow = t.card, surfaceContainer = t.card,
        surfaceContainerHigh = t.card, surfaceContainerHighest = t.card,
    )
    CompositionLocalProvider(LocalTokens provides t) { MaterialTheme(colorScheme = scheme, content = content) }
}

/** The spec's type roles, in the system font; numbers in tabular digits. */
object Type {
    private const val TNUM = "tnum"
    val title = TextStyle(fontSize = 30.sp, lineHeight = 36.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.6).sp)
    val subtitle = TextStyle(fontSize = 15.sp, lineHeight = 21.sp, fontFeatureSettings = TNUM)
    val bubble = TextStyle(fontSize = 16.sp, lineHeight = 23.sp, fontWeight = FontWeight.Medium)
    val section = TextStyle(fontSize = 17.sp, lineHeight = 24.sp, fontWeight = FontWeight.Medium)
    val metric = TextStyle(fontSize = 25.sp, lineHeight = 30.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.5).sp, fontFeatureSettings = TNUM)
    val pill = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight.Medium, fontFeatureSettings = TNUM)
    val chip = TextStyle(fontSize = 12.sp, lineHeight = 14.sp, fontWeight = FontWeight.SemiBold, fontFeatureSettings = TNUM)
    val label = TextStyle(fontSize = 12.sp, lineHeight = 16.sp)
    val note = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontFeatureSettings = TNUM)
    val badge = TextStyle(fontSize = 11.sp, lineHeight = 11.sp, fontWeight = FontWeight.SemiBold)
    val button = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold)
}

val CardShape = RoundedCornerShape(22.dp)

/** A session's dot and word: the app's own status words. */
@Composable
fun sessionStatus(status: String, resources: android.content.res.Resources): Pair<Color, String> {
    val word = Palette.ribbon(status, resources).second
    val t = tokens
    return when (status) {
        "Waiting" -> t.needs
        "Active" -> t.working
        else -> t.idle
    } to word
}

/** Project badge tint by model; the label is always dark (the tints are light). */
fun badgeTint(model: String): Color {
    val m = model.lowercase()
    return when {
        "opus" in m -> Color(0xFFB8A8DC)
        "gpt" in m || "codex" in m -> Color(0xFFA6D8D0)
        "sonnet" in m -> Color(0xFFF0D8A8)
        "haiku" in m -> Color(0xFFF0B429)
        // Light in both modes, as the label is always dark.
        else -> Color(0xFFD7D5D8)
    }
}

val BadgeInk = Color(0xFF171516)

/** A card: card fill, 1px border (ink when selected), radius 22. */
@Composable
fun Modifier.card(selected: Boolean = false): Modifier {
    val t = tokens
    return this
        .clip(CardShape)
        .background(t.card)
        .border(if (selected) 1.5.dp else 1.dp, if (selected) t.ink else t.border, CardShape)
}

/** Tappable with the design's press (scale 0.98) and a ripple in [shape], which also shows focus. */
@Composable
fun Modifier.pressable(shape: Shape, onClick: () -> Unit): Modifier {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.98f else 1f, tween(120), label = "Press")
    return this
        .graphicsLayer { scaleX = scale; scaleY = scale }
        .clip(shape)
        .clickable(interactionSource = source, indication = ripple(), role = Role.Button, onClick = onClick)
}

/** True when the animator duration scale is 0 (Remove animations). */
@Composable
fun motionOff(): Boolean {
    val resolver = LocalContext.current.contentResolver
    return remember { Settings.Global.getFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
}

/**
 * Entrance: fades in and rises [distance], after [order] x 70 ms; once per item (saved, so a
 * lazy item scrolled back in doesn't replay), and not at all with motion off.
 */
@Composable
fun Modifier.rise(order: Int, distance: Dp = 12.dp, scaleFrom: Float = 1f): Modifier {
    val off = motionOff()
    var done by rememberSaveable { mutableStateOf(off) }
    val progress = remember { Animatable(if (done) 1f else 0f) }
    LaunchedEffect(Unit) {
        if (!done) {
            progress.animateTo(1f, tween(400, delayMillis = order.coerceAtMost(8) * 70, easing = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)))
            done = true
        }
    }
    val px = with(LocalDensity.current) { distance.toPx() }
    return graphicsLayer {
        val p = progress.value
        alpha = p
        translationY = (1 - p) * px
        val s = scaleFrom + (1 - scaleFrom) * p
        scaleX = s
        scaleY = s
    }
}

/** 46dp circle, card fill, 1px border, muted icon. */
@Composable
fun RoundButton(icon: ImageVector, description: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    Box(
        modifier
            // A 48dp touch target around the 46dp circle.
            .minimumInteractiveComponentSize()
            .size(46.dp)
            .pressable(CircleShape, onClick)
            .background(t.card)
            .border(1.dp, t.border, CircleShape),
        contentAlignment = Alignment.Center,
    ) { Icon(icon, contentDescription = description, Modifier.size(20.dp), tint = t.muted) }
}

/** Round back at the left, title and subtitle beside it, round actions at the right. */
@Composable
fun Header(title: String, subtitle: String? = null, back: (() -> Unit)? = null, backIcon: ImageVector? = null, backDescription: String? = null, actions: @Composable RowScope.() -> Unit = {}) {
    val t = tokens
    Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 12.dp)) {
        if (back != null) {
            RoundButton(
                backIcon ?: Icons.AutoMirrored.Filled.ArrowBack,
                backDescription ?: stringResource(R.string.back), back, Modifier.padding(top = 1.dp),
            )
            // 20 + 48 (the button's touch target) + 2: the title at 70.
            Spacer(Modifier.width(2.dp))
        }
        // With a back button the title sits as the design's, 14 down; alone, on the buttons' line.
        Column(Modifier.weight(1f).padding(top = if (back != null || subtitle != null) 14.dp else 7.dp)) {
            Text(title, Modifier.semantics { heading() }, style = Type.title, color = t.ink, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (!subtitle.isNullOrEmpty()) Text(subtitle, Modifier.padding(top = 4.dp), style = Type.subtitle, color = t.muted)
        }
        Row(Modifier.padding(top = 1.dp, start = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), content = actions)
    }
}

@Composable
fun Dot(color: Color, size: Dp = 10.dp) = Box(Modifier.size(size).background(color, CircleShape))

/**
 * Status pill: dot, label, then a count chip. [compact]: dot and count only, smaller padding.
 * [horizontal], [vertical]: its padding (14 x 12 in the sky, 12 x 8 on a session card).
 */
@Composable
fun StatusPill(dot: Color, label: String?, count: Int?, modifier: Modifier = Modifier, compact: Boolean = false, horizontal: Dp = 14.dp, vertical: Dp = 12.dp) {
    val t = tokens
    Row(
        modifier
            .clip(RoundedCornerShape(24.dp))
            .background(t.pill)
            .border(1.dp, t.border, RoundedCornerShape(24.dp))
            .padding(horizontal = if (compact) 10.dp else horizontal, vertical = if (compact) 6.dp else vertical),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(dot)
        if (label != null) Text(label, Modifier.padding(start = 6.dp), style = Type.pill, color = t.ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (count != null) {
            val formatted = LocaleFormat.integer(count)
            if (compact) {
                Text(formatted, Modifier.padding(start = 6.dp), style = Type.pill, color = t.ink)
            } else {
                Text(
                    formatted,
                    Modifier
                        .padding(start = 6.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(t.chip)
                        .border(1.dp, t.border, RoundedCornerShape(10.dp))
                        .padding(horizontal = 8.dp, vertical = 3.dp),
                    style = Type.chip, color = t.ink,
                )
            }
        }
    }
}

fun skyBrush(t: Tokens) = Brush.verticalGradient(0f to t.skyTop, 0.52f to t.skyMid, 1f to t.skyBot)

/** The sky band: 12 margin, radius 44, a 10px frame, the vertical sky; content centred. */
@Composable
fun SkyBand(modifier: Modifier = Modifier, compact: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    val t = tokens
    Column(
        modifier
            .padding(horizontal = 12.dp)
            .fillMaxWidth()
            .clip(RoundedCornerShape(44.dp))
            .background(t.skyBorder)
            .padding(10.dp)
            .clip(RoundedCornerShape(34.dp))
            .background(skyBrush(t))
            .heightIn(min = if (compact) 0.dp else 400.dp)
            .padding(horizontal = 18.dp, vertical = if (compact) 18.dp else 32.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
        content = content,
    )
}

/**
 * The speech bubble: radius 22, padding 18 x 22, a rotated-square tail at its lower left.
 * [prefix] (stale data's "Last known") is a muted line of its own above the text.
 */
@Composable
fun Bubble(text: String, modifier: Modifier = Modifier, textAlign: TextAlign = TextAlign.Start, prefix: String? = null) {
    val t = tokens
    Box(modifier.fillMaxWidth()) {
        Box(Modifier.padding(start = 24.dp).align(Alignment.BottomStart).offset(y = 7.dp).size(14.dp).rotate(45f).background(t.bubble, RoundedCornerShape(2.dp)))
        Column(Modifier.fillMaxWidth().background(t.bubble, RoundedCornerShape(22.dp)).padding(horizontal = 22.dp, vertical = 18.dp)) {
            if (prefix != null) Text(prefix, Modifier.padding(bottom = 2.dp), style = Type.note, color = t.muted)
            Text(text, Modifier.fillMaxWidth(), style = Type.bubble, color = t.ink, textAlign = textAlign)
        }
    }
}

/** A notice under the header: a card of muted text. */
@Composable
fun Notice(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        modifier.padding(horizontal = 20.dp).fillMaxWidth().card().padding(horizontal = 20.dp, vertical = 14.dp),
        style = Type.note.copy(fontSize = 15.sp, lineHeight = 21.sp), color = tokens.muted,
    )
}

/** The cost note and other footers: muted 13. */
@Composable
fun Footer(text: String, modifier: Modifier = Modifier, textAlign: TextAlign = TextAlign.Start) =
    Text(text, modifier, style = Type.note, color = tokens.muted, textAlign = textAlign)
