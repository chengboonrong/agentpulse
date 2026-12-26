package io.github.chengboonrong.agentpulse

import android.content.res.Resources
import android.icu.text.CompactDecimalFormat
import java.math.BigDecimal
import java.text.NumberFormat
import java.util.Currency
import java.util.Locale

/**
 * Reformats wire strings from the Mac (`widget_export.rs`) using the device's locale,
 * leaving unknown strings and `"—"` untouched.
 */
object LocaleFormat {
    private val USD = Currency.getInstance("USD")
    private val AMOUNT_RE = Regex("""\d+(?:\.\d+)?""")
    private val MULTIPLIERS = mapOf(
        'k' to 1e3, 'K' to 1e3,
        'm' to 1e6, 'M' to 1e6,
        'b' to 1e9, 'B' to 1e9,
        't' to 1e12, 'T' to 1e12,
    )

    /** `"$6.40"`, `"≈ $6.40"`, `"≈ <$0.01"`, `"$1.24 +?"` → locale USD currency. */
    fun cost(raw: String, locale: Locale = Locale.getDefault()): String {
        var s = raw
        val prefix = StringBuilder()
        if (s.startsWith("≈ ")) {
            prefix.append("≈ ")
            s = s.removePrefix("≈ ")
        }
        if (s.startsWith("<")) {
            prefix.append("<")
            s = s.removePrefix("<")
        }
        if (!s.startsWith("$")) return raw
        s = s.removePrefix("$")
        var suffix = ""
        if (s.endsWith(" +?")) {
            suffix = " +?"
            s = s.removeSuffix(" +?")
        }
        if (!AMOUNT_RE.matches(s)) return raw
        val amount = s.toBigDecimalOrNull()?.takeIf { it >= BigDecimal.ZERO } ?: return raw
        val formatted = NumberFormat.getCurrencyInstance(locale).apply {
            currency = USD
            // Keep USD's two decimal places even when the device locale's own currency has zero (e.g. ja-JP).
            minimumFractionDigits = USD.defaultFractionDigits
            maximumFractionDigits = USD.defaultFractionDigits
        }.format(amount)
        return "$prefix$formatted$suffix"
    }

    /** `"950"`, `"1.2K"`, `"380k"`, `"2.1M"`, `"1.5B"`, `"1.0T"` → locale compact number. */
    fun tokens(raw: String, locale: Locale = Locale.getDefault()): String {
        if (raw.isEmpty() || raw.any(Char::isWhitespace)) return raw
        val mult = MULTIPLIERS[raw.last()]
        val numberPart = if (mult != null) raw.dropLast(1) else raw
        if (numberPart.isEmpty()) return raw
        val parsed = numberPart.toDoubleOrNull()?.takeIf { it.isFinite() && it >= 0.0 } ?: return raw
        val value = if (mult != null) parsed * mult else parsed
        if (!value.isFinite() || value < 0.0) return raw
        return formatCompact(value, locale)
    }

    /** `"38 tok/s"`, `"38.0 tok/s"` → locale number with localized unit. */
    fun outputRate(
        raw: String,
        formatUnit: (String) -> String,
        locale: Locale = Locale.getDefault(),
    ): String {
        if (!raw.endsWith(" tok/s")) return raw
        val numberPart = raw.removeSuffix(" tok/s")
        if (numberPart.isEmpty() || numberPart.any(Char::isWhitespace)) return formatUnit(numberPart)
        val value = numberPart.toDoubleOrNull()?.takeIf { it.isFinite() } ?: return formatUnit(numberPart)
        val digits = if ('.' in numberPart) 1 else 0
        val formatted = NumberFormat.getNumberInstance(locale).apply {
            minimumFractionDigits = digits
            maximumFractionDigits = digits
        }.format(value)
        return formatUnit(formatted)
    }

    fun outputRate(
        raw: String,
        resources: Resources,
        locale: Locale = Locale.getDefault(),
    ): String = outputRate(raw, { resources.getString(R.string.token_rate, it) }, locale)

    /** Whole-number counts in the device's locale. */
    fun integer(value: Int, locale: Locale = Locale.getDefault()): String =
        NumberFormat.getIntegerInstance(locale).format(value)

    private fun formatCompact(value: Double, locale: Locale): String =
        try {
            CompactDecimalFormat.getInstance(locale, CompactDecimalFormat.CompactStyle.SHORT).apply {
                setSignificantDigitsUsed(true)
                setMinimumSignificantDigits(1)
                setMaximumSignificantDigits(3)
            }.format(value)
        } catch (_: RuntimeException) {
            // Plain JVM unit tests load android.jar stubs for android.icu; fall back to JDK's compact formatter.
            jvmCompactFormat(value, locale)
        }

    private fun jvmCompactFormat(value: Double, locale: Locale): String {
        val styleClass = Class.forName("java.text.NumberFormat\$Style")
        val shortStyle = styleClass.getField("SHORT").get(null)
        val method = NumberFormat::class.java.getMethod("getCompactNumberInstance", Locale::class.java, styleClass)
        val formatter = method.invoke(null, locale, shortStyle) as NumberFormat
        formatter.minimumFractionDigits = 0
        formatter.maximumFractionDigits = 2
        return formatter.format(value)
    }
}
