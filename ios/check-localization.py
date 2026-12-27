#!/usr/bin/env python3
"""Check iOS localization catalogs, shipped Swift strings, and placeholders.

Exits non-zero if any shipped iOS string lacks a translation in any shipped
language (en, zh-Hans, zh-Hant, ja, ms), if any translation's format
placeholders do not match its English source, or if iOS Info.plist / XcodeGen
metadata omits those languages.
"""

from __future__ import annotations

import json
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REQUIRED_LANGUAGES = ("en", "zh-Hans", "zh-Hant", "ja", "ms")

# Format specifiers used by Apple String Catalogs / Swift string interpolation.
# Escaped percent signs (%%) are matched separately so stray single '%' is caught.
FORMAT_SPEC_RE = re.compile(
    r"%(?:(?P<pos>\d+)\$)?(?P<flags>[-+ #0]*)(?P<width>\d*)(?:\.(?P<prec>\d+))?"
    r"(?P<len>hh|h|ll|l|j|z|t|q)?(?P<conv>[@dDuUxXoOfeEgGcCsSpaf])"
)

# Brand / technical literals that are intentionally untranslated.
UNTRANSLATED_LITERALS = {
    "AgentPulse",
    "—",
}

# Wire fields from widget_export.rs that must pass through LocaleFormat before display.
RAW_WIRE_INTERP_RE = re.compile(
    r"\\\((?![^)]*\bLocaleFormat\.)[^)]*(?:\.today\.(?:cost|tokens)|\.outputRate|\b(?:session|s)\.(?:cost|tokens))\b[^)]*\)"
)


def extract_placeholders(text: str) -> tuple[dict[int, str], list[str]]:
    """Return ({1-based position: normalized type}, [errors])."""
    errors: list[str] = []
    specs: dict[int, str] = {}
    auto_pos = 1
    i = 0
    while i < len(text):
        if text[i] != "%":
            i += 1
            continue
        if i + 1 < len(text) and text[i + 1] == "%":
            i += 2
            continue
        m = FORMAT_SPEC_RE.match(text, i)
        if not m:
            errors.append(f"invalid or unescaped '%' at offset {i} in {text!r}")
            i += 1
            continue
        pos = int(m.group("pos")) if m.group("pos") else auto_pos
        if not m.group("pos"):
            auto_pos += 1
        spec_type = (m.group("len") or "") + m.group("conv")
        if pos in specs and specs[pos] != spec_type:
            errors.append(
                f"conflicting placeholder types at position {pos} in {text!r}: "
                f"{specs[pos]} vs {spec_type}"
            )
        specs[pos] = spec_type
        i = m.end()
    return specs, errors


def localized_variants(entry: dict) -> list[tuple[str, str, str]]:
    """Return [(variant_name, state, value)] for a single language localization."""
    if "stringUnit" in entry:
        unit = entry["stringUnit"]
        return [("", unit.get("state", ""), unit.get("value", ""))]
    variants: list[tuple[str, str, str]] = []
    plural = entry.get("variations", {}).get("plural", {})
    for form, sub in sorted(plural.items()):
        unit = sub.get("stringUnit", {})
        variants.append((f".{form}", unit.get("state", ""), unit.get("value", "")))
    return variants


def check_catalog(path: Path, keys_to_check: set[str] | None = None) -> tuple[dict, list[str]]:
    errors: list[str] = []
    data = json.loads(path.read_text(encoding="utf-8"))
    if data.get("sourceLanguage") != "en":
        errors.append(f"{path}: sourceLanguage must be 'en', got {data.get('sourceLanguage')!r}")

    strings = data.get("strings", {})
    target_keys = sorted(strings.keys()) if keys_to_check is None else sorted(keys_to_check)

    for key in target_keys:
        if key not in strings:
            errors.append(f"{path}: missing key {key!r}")
            continue
        locs = strings[key].get("localizations", {})
        if "en" not in locs:
            errors.append(f"{path}: key {key!r} missing 'en' localization")
            continue

        en_variants = localized_variants(locs["en"])
        if not en_variants:
            errors.append(f"{path}: key {key!r} has empty 'en' localization")
            continue

        en_specs: dict[int, str] | None = None
        for vname, state, value in en_variants:
            if state != "translated" or not value.strip():
                errors.append(f"{path}: key {key!r} [en{vname}] is not translated")
            specs, ph_errors = extract_placeholders(value)
            for err in ph_errors:
                errors.append(f"{path}: key {key!r} [en{vname}]: {err}")
            if en_specs is None:
                en_specs = specs
            elif specs != en_specs:
                errors.append(
                    f"{path}: key {key!r} [en{vname}] placeholders {specs} "
                    f"differ from baseline {en_specs}"
                )

        assert en_specs is not None
        for lang in REQUIRED_LANGUAGES:
            if lang == "en":
                continue
            if lang not in locs:
                errors.append(f"{path}: key {key!r} missing {lang!r} localization")
                continue
            variants = localized_variants(locs[lang])
            if not variants:
                errors.append(f"{path}: key {key!r} has empty {lang!r} localization")
                continue
            for vname, state, value in variants:
                if state != "translated" or not value.strip():
                    errors.append(f"{path}: key {key!r} [{lang}{vname}] is not translated")
                specs, ph_errors = extract_placeholders(value)
                for err in ph_errors:
                    errors.append(f"{path}: key {key!r} [{lang}{vname}]: {err}")
                if specs != en_specs:
                    errors.append(
                        f"{path}: key {key!r} [{lang}{vname}] placeholders {specs} "
                        f"do not match English {en_specs} (value={value!r})"
                    )
    return strings, errors


def swift_literal_to_key(raw: str) -> str:
    """Convert a Swift interpolated string literal to its String Catalog key."""
    # Unescape common Swift escapes first (except interpolated segments).
    out: list[str] = []
    i = 0
    while i < len(raw):
        if raw[i] == "\\" and i + 1 < len(raw):
            nxt = raw[i + 1]
            if nxt == "(":
                # Find matching closing parenthesis.
                depth = 1
                j = i + 2
                while j < len(raw) and depth > 0:
                    if raw[j] == "(":
                        depth += 1
                    elif raw[j] == ")":
                        depth -= 1
                    j += 1
                expr = raw[i + 2 : j - 1].strip()
                out.append(infer_placeholder(expr))
                i = j
                continue
            elif nxt == "n":
                out.append("\n")
                i += 2
                continue
            elif nxt == '"':
                out.append('"')
                i += 2
                continue
            elif nxt == "\\":
                out.append("\\")
                i += 2
                continue
        if raw[i] == "%":
            out.append("%%")
        else:
            out.append(raw[i])
        i += 1
    return "".join(out)


def infer_placeholder(expr: str) -> str:
    """Infer %lld vs %@ for SwiftUI/String(localized:) interpolations in ios/."""
    if "format:" in expr or "style:" in expr or "formatted(" in expr:
        return "%@"
    int_hints = (
        ".waiting",
        ".active",
        ".idle",
        ".percent",
        " - 1",
        " + ",
        "100 -",
    )
    if expr in {"n", "count", "a.waiting", "a.active", "a.idle"} or any(
        h in expr for h in int_hints
    ):
        return "%lld"
    return "%@"


def scan_swift_string_literal(text: str, quote_idx: int) -> tuple[str, int]:
    """Read a Swift double-quoted string literal starting at quote_idx."""
    assert text[quote_idx] == '"'
    i = quote_idx + 1
    buf: list[str] = []
    while i < len(text):
        ch = text[i]
        if ch == "\\" and i + 1 < len(text):
            nxt = text[i + 1]
            if nxt == "(":
                buf.append("\\(")
                i += 2
                depth = 1
                while i < len(text) and depth > 0:
                    if text[i] == '"':
                        inner, end_i = scan_swift_string_literal(text, i)
                        buf.append('"')
                        buf.append(inner)
                        buf.append('"')
                        i = end_i
                        continue
                    if text[i] == "(":
                        depth += 1
                    elif text[i] == ")":
                        depth -= 1
                    buf.append(text[i])
                    i += 1
                continue
            buf.append(ch)
            buf.append(nxt)
            i += 2
            continue
        if ch == '"':
            return "".join(buf), i + 1
        buf.append(ch)
        i += 1
    raise ValueError(f"unterminated string literal at offset {quote_idx}")


# Swift APIs in ios/ whose first string literal argument is localized.
LOCALIZED_CALL_RE = re.compile(
    r"""
    (?:
        String\s*\(\s*localized:\s*
      | LocalizedStringResource\s*\(\s*
      | LocalizedStringKey\s*\(\s*
      | \bText\s*\(\s*
      | \bLabel\s*\(\s*
      | \bButton\s*\(\s*
      | \bToggle\s*\(\s*
      | \bContentUnavailableView\s*\(\s*
      | \bLabeledContent\s*\(\s*
      | \bProgressView\s*\(\s*
      | \bTextField\s*\(\s*
      | \bRoundButton\s*\(\s*title:\s*
      | \bPrimaryButton\s*\(\s*title:\s*
      | \bCardSection\s*\(\s*title:\s*
      | \.navigationTitle\s*\(\s*
      | \.confirmationDialog\s*\(\s*
      | \.configurationDisplayName\s*\(\s*
      | \.description\s*\(\s*
      | \bmetric\s*\(\s*
      | \brow\s*\(\s*
      | back:\s*(?:[^,\n]*\?\s*)?\(\s*
    )
    "
    """,
    re.VERBOSE,
)

TABLE_RE = re.compile(r'\btable(?:Name)?:\s*"([^"]+)"')


def call_tail_until_close(source: str, open_paren_idx: int) -> tuple[str, int]:
    """Return text from open_paren_idx to its matching ')', and index after ')'."""
    depth = 0
    i = open_paren_idx
    while i < len(source):
        ch = source[i]
        if ch == '"':
            _, i = scan_swift_string_literal(source, i)
            continue
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                return source[open_paren_idx : i + 1], i + 1
        i += 1
    return source[open_paren_idx:], len(source)


def extract_ios_swift_keys(ios_dir: Path) -> list[tuple[Path, int, str, str]]:
    """Return [(file, line, table, key)] for localized string calls in ios/."""
    found: list[tuple[Path, int, str, str]] = []
    for swift_file in sorted(ios_dir.rglob("*.swift")):
        if swift_file.name == "Fixtures.swift" or "node_modules" in swift_file.relative_to(ios_dir).parts:
            continue
        # Strip line comments so commented examples are ignored.
        lines = swift_file.read_text(encoding="utf-8").splitlines()
        cleaned_lines = [
            "" if line.lstrip().startswith("//") else line for line in lines
        ]
        source = "\n".join(cleaned_lines)
        for m in LOCALIZED_CALL_RE.finditer(source):
            quote_idx = m.end() - 1
            raw, end_idx = scan_swift_string_literal(source, quote_idx)
            key = swift_literal_to_key(raw)
            if not key or key in UNTRANSLATED_LITERALS:
                continue
            # Inspect only the enclosing call's argument list for table:/tableName:.
            open_paren = source.rfind("(", m.start(), quote_idx)
            call_args, after_call = call_tail_until_close(source, open_paren)
            table_scope = call_args[end_idx - open_paren :]
            if m.group(0).lstrip().startswith("LocalizedStringKey"):
                # e.g. metric(LocalizedStringKey("Output"), LocaleFormat.outputRate(...), table: "Phone")
                outer_open = source.rfind("(", 0, m.start())
                if outer_open != -1:
                    outer_args, _ = call_tail_until_close(source, outer_open)
                    table_scope = outer_args[after_call - outer_open :]
            tm = TABLE_RE.search(table_scope)
            table = tm.group(1) if tm else "Localizable"
            line_no = source.count("\n", 0, m.start()) + 1
            found.append((swift_file, line_no, table, key))
    return found


def check_metadata(ios_dir: Path, repo_root: Path) -> list[str]:
    errors: list[str] = []
    for yml_rel in ("ios/project.yml", "macos/project.yml"):
        project_yml = (repo_root / yml_rel).read_text(encoding="utf-8")
        m = re.search(r"knownRegions:\s*\[([^\]]+)\]", project_yml)
        if not m:
            errors.append(f"{yml_rel}: missing knownRegions")
        else:
            regions = {r.strip() for r in m.group(1).split(",")}
            for lang in REQUIRED_LANGUAGES:
                if lang not in regions:
                    errors.append(f"{yml_rel}: knownRegions missing {lang!r}")

    for plist_rel in (
        "ios/App/Info.plist",
        "ios/Widget/Info.plist",
        "ios/Notifications/Info.plist",
        "ios/WatchWidget/Info.plist",
        "macos/Widgets/Info.plist",
    ):
        plist_path = repo_root / plist_rel
        with plist_path.open("rb") as f:
            plist = plistlib.load(f)
        locs = set(plist.get("CFBundleLocalizations", []))
        for lang in REQUIRED_LANGUAGES:
            if lang not in locs:
                errors.append(
                    f"{plist_path}: CFBundleLocalizations missing {lang!r}"
                )

    ios_project_yml = (ios_dir / "project.yml").read_text(encoding="utf-8")
    info_catalog = json.loads(
        (ios_dir / "App/InfoPlist.xcstrings").read_text(encoding="utf-8")
    )
    info_strings = info_catalog.get("strings", {})
    for usage_key in re.findall(r"INFOPLIST_KEY_(NS\w+UsageDescription):", ios_project_yml):
        if usage_key not in info_strings:
            errors.append(
                f"ios/App/InfoPlist.xcstrings: missing permission prompt {usage_key!r}"
            )
    return errors


def check_locale_formatting_usage(repo_root: Path) -> list[str]:
    """Ensure shared LocaleFormat is single-sourced and wire strings are not rendered raw."""
    errors: list[str] = []
    shared_formatter = repo_root / "macos/Shared/LocaleFormat.swift"
    duplicate_formatter = repo_root / "ios/App/LocaleFormat.swift"
    if not shared_formatter.is_file():
        errors.append("missing shared formatter: macos/Shared/LocaleFormat.swift")
    if duplicate_formatter.exists():
        errors.append("duplicate formatter found: ios/App/LocaleFormat.swift (use macos/Shared/LocaleFormat.swift)")

    for root in (repo_root / "ios", repo_root / "macos/Shared"):
        for swift_file in sorted(root.rglob("*.swift")):
            if swift_file.name in {"Fixtures.swift", "LocaleFormat.swift", "Payload.swift"}:
                continue
            if "node_modules" in swift_file.relative_to(root).parts:
                continue
            lines = swift_file.read_text(encoding="utf-8").splitlines()
            cleaned = "\n".join(
                "" if line.lstrip().startswith("//") else line for line in lines
            )
            for m in LOCALIZED_CALL_RE.finditer(cleaned):
                quote_idx = m.end() - 1
                raw, _ = scan_swift_string_literal(cleaned, quote_idx)
                if RAW_WIRE_INTERP_RE.search(raw):
                    line_no = cleaned.count("\n", 0, m.start()) + 1
                    errors.append(
                        f"{swift_file}:{line_no}: raw wire value interpolated in UI string "
                        f"without LocaleFormat: {raw!r}"
                    )
    return errors


LOCALE_FORMAT_HARNESS = r"""
import Foundation

func check(_ cond: Bool, _ msg: String) {
    if !cond {
        FileHandle.standardError.write(Data("FAIL: \(msg)\n".utf8))
        exit(1)
    }
}

let locales = ["en_US", "zh_Hans_CN", "zh_Hans_MY", "zh_Hant_TW", "ja_JP", "ms_MY", "de_DE", "tr_TR"]

for id in locales {
    let loc = Locale(identifier: id)

    // Passthrough for unavailable and unknown values.
    check(LocaleFormat.cost("—", locale: loc) == "—", "\(id) cost dash")
    check(LocaleFormat.cost("free", locale: loc) == "free", "\(id) cost unknown")
    check(LocaleFormat.tokens("—", locale: loc) == "—", "\(id) tokens dash")
    check(LocaleFormat.tokens("n/a", locale: loc) == "n/a", "\(id) tokens unknown")
    check(LocaleFormat.outputRate("—", locale: loc) == "—", "\(id) rate dash")

    // Costs always format in USD with locale conventions, preserving prefixes/suffixes.
    let expected640 = Decimal(string: "6.40")!.formatted(.currency(code: "USD").locale(loc))
    let expected001 = Decimal(string: "0.01")!.formatted(.currency(code: "USD").locale(loc))
    let expected124 = Decimal(string: "1.24")!.formatted(.currency(code: "USD").locale(loc))
    let expected1234 = Decimal(string: "1234.50")!.formatted(.currency(code: "USD").locale(loc))
    check(LocaleFormat.cost("$6.40", locale: loc) == expected640, "\(id) $6.40")
    check(LocaleFormat.cost("≈ $6.40", locale: loc) == "≈ \(expected640)", "\(id) approx $6.40")
    check(LocaleFormat.cost("≈ <$0.01", locale: loc) == "≈ <\(expected001)", "\(id) approx <$0.01")
    check(LocaleFormat.cost("$1.24 +?", locale: loc) == "\(expected124) +?", "\(id) $1.24 +?")
    check(LocaleFormat.cost("$1234.50", locale: loc) == expected1234, "\(id) $1234.50")

    // Tokens format with locale compact notation and up to 3 significant digits.
    for (raw, val) in [("0", 0.0), ("950", 950.0), ("1.2K", 1200.0), ("380k", 380_000.0), ("2.1M", 2_100_000.0), ("104M", 104_000_000.0), ("1.5B", 1_500_000_000.0), ("1.0T", 1_000_000_000_000.0)] {
        let expected = val.formatted(.number.notation(.compactName).precision(.significantDigits(1...3)).locale(loc))
        check(LocaleFormat.tokens(raw, locale: loc) == expected, "\(id) tokens \(raw)")
    }
}

// Spot-check concrete locale expectations across shipped and non-US locales.
check(LocaleFormat.cost("≈ $6.40", locale: Locale(identifier: "en_US")) == "≈ $6.40", "en_US cost")
check(LocaleFormat.cost("≈ $6.40", locale: Locale(identifier: "zh_Hans_MY")) == "≈ US$6.40", "zh_Hans_MY cost")
check(LocaleFormat.cost("≈ $6.40", locale: Locale(identifier: "ms_MY")) == "≈ USD6.40", "ms_MY cost")
check(LocaleFormat.cost("≈ $6.40", locale: Locale(identifier: "de_DE")).contains("6,40"), "de_DE decimal comma")
check(LocaleFormat.tokens("2.1M", locale: Locale(identifier: "en_US")) == "2.1M", "en_US tokens")
check(LocaleFormat.tokens("2.1M", locale: Locale(identifier: "zh_Hans_MY")) == "210万", "zh_Hans_MY tokens 2.1M")
check(LocaleFormat.tokens("104M", locale: Locale(identifier: "zh_Hans_MY")) == "1.04亿", "zh_Hans_MY tokens 104M")
check(LocaleFormat.tokens("2.1M", locale: Locale(identifier: "ms_MY")) == "2.1J", "ms_MY tokens 2.1M")
check(LocaleFormat.tokens("2.1M", locale: Locale(identifier: "de_DE")).contains("2,1"), "de_DE tokens decimal comma")
check(LocaleFormat.outputRate("38.0 tok/s", locale: Locale(identifier: "de_DE")).contains("38,0"), "de_DE outputRate decimal comma")
check(LocaleFormat.outputRate("38 tok/s", locale: Locale(identifier: "en_US")).contains("38"), "en_US outputRate")
"""


def check_locale_format_behavior(repo_root: Path) -> list[str]:
    """Compile and run LocaleFormat checks against macos/Shared/LocaleFormat.swift."""
    formatter = repo_root / "macos/Shared/LocaleFormat.swift"
    if not formatter.is_file():
        return []
    swiftc = shutil.which("swiftc")
    if not swiftc:
        if sys.platform == "darwin":
            return ["swiftc not found; cannot verify LocaleFormat behavior"]
        return []
    with tempfile.TemporaryDirectory(prefix="agentpulse-locale-check-") as tmp:
        tmp_path = Path(tmp)
        main_swift = tmp_path / "main.swift"
        binary = tmp_path / "locale-check"
        main_swift.write_text(LOCALE_FORMAT_HARNESS, encoding="utf-8")
        comp = subprocess.run(
            [swiftc, str(formatter), str(main_swift), "-o", str(binary)],
            capture_output=True,
            text=True,
        )
        if comp.returncode != 0:
            return [f"failed to compile LocaleFormat check: {comp.stderr.strip()}"]
        run = subprocess.run([str(binary)], capture_output=True, text=True)
        if run.returncode != 0:
            return [f"LocaleFormat check failed: {run.stderr.strip()}"]
    return []


def main() -> int:
    ios_dir = Path(__file__).resolve().parent
    repo_root = ios_dir.parent

    errors: list[str] = []

    # 1. Validate iOS-owned String Catalogs and the shared catalogs shipped in iOS targets.
    phone_strings, e = check_catalog(ios_dir / "App/Phone.xcstrings")
    errors.extend(e)
    _, e = check_catalog(ios_dir / "App/InfoPlist.xcstrings")
    errors.extend(e)
    shared_strings, e = check_catalog(repo_root / "macos/Shared/Localizable.xcstrings")
    errors.extend(e)
    link_strings, e = check_catalog(
        repo_root / "link/Sources/AgentPulsePhone/Resources/Localizable.xcstrings"
    )
    errors.extend(e)

    # 2. Verify every localized string literal in ios/ and shared macos/Shared/ Swift code
    #    compiled by iOS targets exists in its table.
    catalogs = {
        "Localizable": shared_strings,
        "Phone": phone_strings,
    }
    swift_keys = extract_ios_swift_keys(ios_dir) + extract_ios_swift_keys(
        repo_root / "macos/Shared"
    )
    for swift_file, line_no, table, key in swift_keys:
        if table not in catalogs:
            errors.append(f"{swift_file}:{line_no}: unknown string table {table!r} for {key!r}")
            continue
        if key not in catalogs[table]:
            errors.append(
                f"{swift_file}:{line_no}: key {key!r} missing from table {table!r}"
            )

    # 3. Verify XcodeGen regions, Info.plist localizations, and permission prompts.
    errors.extend(check_metadata(ios_dir, repo_root))

    # 4. Verify shared LocaleFormat usage and locale formatting behavior.
    errors.extend(check_locale_formatting_usage(repo_root))
    errors.extend(check_locale_format_behavior(repo_root))

    if errors:
        print("iOS localization check FAILED:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"iOS localization check passed: "
        f"{len(swift_keys)} Swift references verified across "
        f"{len(phone_strings)} Phone, {len(shared_strings)} shared, "
        f"2 InfoPlist, and {len(link_strings)} alert/error strings "
        f"for {', '.join(REQUIRED_LANGUAGES)}."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
