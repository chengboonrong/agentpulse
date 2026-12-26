package io.github.chengboonrong.agentpulse

import java.math.BigDecimal
import java.text.NumberFormat
import java.util.Currency
import java.util.Locale
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class LocaleFormatTest {
    private val shippedLocales = listOf(
        Locale.forLanguageTag("en-US"),
        Locale.forLanguageTag("zh-Hans-CN"),
        Locale.forLanguageTag("zh-Hans-MY"),
        Locale.forLanguageTag("zh-Hant-TW"),
        Locale.forLanguageTag("ja-JP"),
        Locale.forLanguageTag("ms-MY"),
    )

    private val extraLocales = listOf(
        Locale.forLanguageTag("de-DE"),
        Locale.forLanguageTag("tr-TR"),
    )

    private fun expectedUsd(amount: String, locale: Locale): String {
        val usd = Currency.getInstance("USD")
        return NumberFormat.getCurrencyInstance(locale).apply {
            currency = usd
            minimumFractionDigits = usd.defaultFractionDigits
            maximumFractionDigits = usd.defaultFractionDigits
        }.format(BigDecimal(amount))
    }

    @Test
    fun passthroughUnavailableAndUnknownValuesAcrossLocales() {
        for (locale in shippedLocales + extraLocales) {
            val tag = locale.toLanguageTag()
            for (raw in listOf("", "—", "free", "$", "$-1.00", "$1e9999999", "$6.40 extra", "≈ free")) {
                assertEquals(raw, LocaleFormat.cost(raw, locale), "$tag cost($raw)")
            }
            for (raw in listOf("", "—", "n/a", "K", "1.2X", "-5", "NaN", "Infinity", " 1.2K")) {
                assertEquals(raw, LocaleFormat.tokens(raw, locale), "$tag tokens($raw)")
            }
            for (raw in listOf("", "—", "0", "38", "n/a")) {
                assertEquals(raw, LocaleFormat.outputRate(raw, { "$it tok/s" }, locale), "$tag outputRate($raw)")
            }
        }
    }

    @Test
    fun formatsWireCostsInUsdPreservingPrefixesAndSuffixes() {
        for (locale in shippedLocales + extraLocales) {
            val tag = locale.toLanguageTag()
            val p640 = expectedUsd("6.40", locale)
            val p001 = expectedUsd("0.01", locale)
            val p000 = expectedUsd("0.00", locale)
            val p124 = expectedUsd("1.24", locale)
            val p1234 = expectedUsd("1234.50", locale)

            assertEquals(p640, LocaleFormat.cost("$6.40", locale), "$tag $6.40")
            assertEquals(p000, LocaleFormat.cost("$0.00", locale), "$tag $0.00")
            assertEquals("<$p001", LocaleFormat.cost("<$0.01", locale), "$tag <$0.01")
            assertEquals("≈ $p640", LocaleFormat.cost("≈ $6.40", locale), "$tag approx $6.40")
            assertEquals("≈ <$p001", LocaleFormat.cost("≈ <$0.01", locale), "$tag approx <$0.01")
            assertEquals("$p124 +?", LocaleFormat.cost("$1.24 +?", locale), "$tag $1.24 +?")
            assertEquals(p1234, LocaleFormat.cost("$1234.50", locale), "$tag $1234.50")
        }
    }

    @Test
    fun spotChecksConcreteLocaleCostConventions() {
        assertEquals("≈ $6.40", LocaleFormat.cost("≈ $6.40", Locale.forLanguageTag("en-US")))
        assertEquals("≈ US$6.40", LocaleFormat.cost("≈ $6.40", Locale.forLanguageTag("zh-Hans-MY")))
        assertEquals("≈ US$6.40", LocaleFormat.cost("≈ $6.40", Locale.forLanguageTag("zh-Hant-TW")))
        assertEquals("≈ USD6.40", LocaleFormat.cost("≈ $6.40", Locale.forLanguageTag("ms-MY")))
        // Japanese keeps two USD fractional digits instead of rounding to yen's zero decimals.
        assertTrue(LocaleFormat.cost("≈ <$0.01", Locale.forLanguageTag("ja-JP")).contains("0.01"))
        assertTrue(LocaleFormat.cost("≈ $6.40", Locale.forLanguageTag("ja-JP")).contains("6.40"))
        assertTrue(LocaleFormat.cost("≈ $6.40", Locale.forLanguageTag("de-DE")).contains("6,40"))
    }

    @Test
    fun formatsCompactTokensAcrossShippedAndNonUsLocales() {
        val en = Locale.forLanguageTag("en-US")
        assertEquals("0", LocaleFormat.tokens("0", en))
        assertEquals("950", LocaleFormat.tokens("950", en))
        assertEquals("1.2K", LocaleFormat.tokens("1.2K", en))
        assertEquals("380K", LocaleFormat.tokens("380k", en))
        assertEquals("2.1M", LocaleFormat.tokens("2.1M", en))
        assertEquals("104M", LocaleFormat.tokens("104M", en))
        assertEquals("1.5B", LocaleFormat.tokens("1.5B", en))
        assertEquals("1T", LocaleFormat.tokens("1.0T", en))

        val zhHans = Locale.forLanguageTag("zh-Hans-CN")
        assertEquals("950", LocaleFormat.tokens("950", zhHans))
        assertEquals("38万", LocaleFormat.tokens("380k", zhHans))
        assertEquals("210万", LocaleFormat.tokens("2.1M", zhHans))
        assertEquals("1.04亿", LocaleFormat.tokens("104M", zhHans))
        assertEquals("15亿", LocaleFormat.tokens("1.5B", zhHans))
        assertEquals("1万亿", LocaleFormat.tokens("1.0T", zhHans))

        val zhHant = Locale.forLanguageTag("zh-Hant-TW")
        assertEquals("38萬", LocaleFormat.tokens("380k", zhHant))
        assertEquals("210萬", LocaleFormat.tokens("2.1M", zhHant))
        assertEquals("1.04億", LocaleFormat.tokens("104M", zhHant))
        assertEquals("15億", LocaleFormat.tokens("1.5B", zhHant))
        assertEquals("1兆", LocaleFormat.tokens("1.0T", zhHant))

        val ja = Locale.forLanguageTag("ja-JP")
        assertEquals("38万", LocaleFormat.tokens("380k", ja))
        assertEquals("210万", LocaleFormat.tokens("2.1M", ja))
        assertEquals("1.04億", LocaleFormat.tokens("104M", ja))
        assertEquals("15億", LocaleFormat.tokens("1.5B", ja))
        assertEquals("1兆", LocaleFormat.tokens("1.0T", ja))

        val ms = Locale.forLanguageTag("ms-MY")
        assertEquals("1.2K", LocaleFormat.tokens("1.2K", ms))
        assertEquals("380K", LocaleFormat.tokens("380k", ms))
        assertEquals("2.1J", LocaleFormat.tokens("2.1M", ms))
        assertEquals("104J", LocaleFormat.tokens("104M", ms))
        assertEquals("1.5B", LocaleFormat.tokens("1.5B", ms))
        assertEquals("1T", LocaleFormat.tokens("1.0T", ms))

        assertTrue(LocaleFormat.tokens("2.1M", Locale.forLanguageTag("de-DE")).contains("2,1"))
    }

    @Test
    fun formatsOutputRateNumbersWithLocalizedUnit() {
        assertEquals("38 tok/s", LocaleFormat.outputRate("38 tok/s", { "$it tok/s" }, Locale.forLanguageTag("en-US")))
        assertEquals("38.0 tok/s", LocaleFormat.outputRate("38.0 tok/s", { "$it tok/s" }, Locale.forLanguageTag("en-US")))
        assertEquals("1,234.5 tok/s", LocaleFormat.outputRate("1234.5 tok/s", { "$it tok/s" }, Locale.forLanguageTag("en-US")))
        assertEquals("38.0 Token/秒", LocaleFormat.outputRate("38.0 tok/s", { "$it Token/秒" }, Locale.forLanguageTag("zh-Hans-CN")))
        assertEquals("38.0 トークン/秒", LocaleFormat.outputRate("38.0 tok/s", { "$it トークン/秒" }, Locale.forLanguageTag("ja-JP")))
        assertEquals("38.0 token/s", LocaleFormat.outputRate("38.0 tok/s", { "$it token/s" }, Locale.forLanguageTag("ms-MY")))
        assertEquals("38,0 tok/s", LocaleFormat.outputRate("38.0 tok/s", { "$it tok/s" }, Locale.forLanguageTag("de-DE")))
        assertEquals("— tok/s", LocaleFormat.outputRate("— tok/s", { "$it tok/s" }, Locale.forLanguageTag("en-US")))
    }

    @Test
    fun formatsIntegersAndElapsedDurations() {
        assertEquals("1,234", LocaleFormat.integer(1234, Locale.forLanguageTag("en-US")))
        assertEquals("1.234", LocaleFormat.integer(1234, Locale.forLanguageTag("de-DE")))
        assertEquals("0:00", elapsed(-500, Locale.forLanguageTag("en-US")))
        assertEquals("4:05", elapsed(245_000, Locale.forLanguageTag("en-US")))
        assertEquals("1:04:05", elapsed(3_845_000, Locale.forLanguageTag("en-US")))
    }

    @Test
    fun parsesPlanLimitLabelsForLocalization() {
        assertEquals("Codex" to LimitWindow.Hours(5), parseLimitLabel("Codex 5h"))
        assertEquals("Claude Code" to LimitWindow.Weekly, parseLimitLabel("Claude Code weekly"))
        assertEquals("Claude Code" to LimitWindow.Daily, parseLimitLabel("Claude Code daily"))
        assertEquals("Codex" to LimitWindow.Plan, parseLimitLabel("Codex plan"))
        assertEquals("Codex" to LimitWindow.Days(2), parseLimitLabel("Codex 2d"))
        assertEquals("Codex" to LimitWindow.Minutes(30), parseLimitLabel("Codex 30m"))
        assertEquals("Codex" to LimitWindow.Minutes(0), parseLimitLabel("Codex 0m"))
        assertNull(parseLimitLabel("Codex"))
        assertNull(parseLimitLabel("Codex 5x"))
        assertNull(parseLimitLabel("Codex -5h"))
        assertNull(parseLimitLabel(" 5h"))
    }
}
