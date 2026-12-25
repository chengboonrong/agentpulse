import Foundation

/// Reformats wire strings from the Mac (`widget_export.rs`) using the device's locale,
/// leaving unknown strings and `"—"` untouched.
enum LocaleFormat {
    /// `"$6.40"`, `"≈ $6.40"`, `"≈ <$0.01"`, `"$1.24 +?"` → locale USD currency.
    static func cost(_ raw: String, locale: Locale = .current) -> String {
        var s = raw[...]
        var prefix = ""
        if s.hasPrefix("≈ ") {
            prefix += "≈ "
            s = s.dropFirst(2)
        }
        if s.hasPrefix("<") {
            prefix += "<"
            s = s.dropFirst()
        }
        guard s.hasPrefix("$") else { return raw }
        s = s.dropFirst()
        var suffix = ""
        if s.hasSuffix(" +?") {
            suffix = " +?"
            s = s.dropLast(3)
        }
        guard !s.isEmpty, let amount = Decimal(string: String(s), locale: Locale(identifier: "en_US_POSIX")) else {
            return raw
        }
        let formatted = amount.formatted(.currency(code: "USD").locale(locale))
        return "\(prefix)\(formatted)\(suffix)"
    }

    /// `"950"`, `"1.2K"`, `"380k"`, `"2.1M"`, `"1.5B"`, `"1.0T"` → locale compact number.
    static func tokens(_ raw: String, locale: Locale = .current) -> String {
        guard !raw.isEmpty else { return raw }
        let multipliers: [Character: Double] = [
            "k": 1e3, "K": 1e3,
            "m": 1e6, "M": 1e6,
            "b": 1e9, "B": 1e9,
            "t": 1e12, "T": 1e12,
        ]
        let value: Double
        if let last = raw.last, let mult = multipliers[last] {
            guard let n = Double(raw.dropLast()) else { return raw }
            value = n * mult
        } else {
            guard let n = Double(raw) else { return raw }
            value = n
        }
        guard value.isFinite, value >= 0 else { return raw }
        return value.formatted(.number.notation(.compactName).precision(.significantDigits(1...3)).locale(locale))
    }

    /// `"38 tok/s"`, `"38.0 tok/s"` → locale number with localized unit.
    static func outputRate(_ raw: String, locale: Locale = .current) -> String {
        guard raw.hasSuffix(" tok/s") else { return raw }
        let numberPart = String(raw.dropLast(6))
        guard let value = Double(numberPart), value.isFinite else {
            return String(localized: "\(numberPart) tok/s")
        }
        let formatted = numberPart.contains(".")
            ? value.formatted(.number.precision(.fractionLength(1)).locale(locale))
            : value.formatted(.number.precision(.fractionLength(0)).locale(locale))
        return String(localized: "\(formatted) tok/s")
    }
}
