#!/usr/bin/env python3
"""Check Android string resources, plural parity, placeholders, and wire formatting.

Exits non-zero if any shipped Android string or plural lacks a translation in any
shipped locale (en, zh-Hans, zh-Hant, ja, ms), if any translation's format
placeholders do not match its English source, if locale metadata is missing, if
Kotlin/XML references an unknown resource, or if Kotlin UI code renders raw Mac
wire fields without LocaleFormat.
"""

from __future__ import annotations

import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

REQUIRED_LOCALES = (
    ("en", "values"),
    ("zh-Hans", "values-b+zh+Hans"),
    ("zh-Hant", "values-b+zh+Hant"),
    ("ja", "values-ja"),
    ("ms", "values-ms"),
)

REQUIRED_PLURAL_QUANTITIES = {
    "en": {"one", "other"},
    "zh-Hans": {"other"},
    "zh-Hant": {"other"},
    "ja": {"other"},
    "ms": {"other"},
}

# Java/Android Formatter conversion specifiers (%% and %n are skipped separately).
FORMAT_SPEC_RE = re.compile(
    r"%(?:(?P<pos>\d+)\$)?(?P<flags>[-#+ 0,(<]*)(?P<width>\d*)(?:\.(?P<prec>\d+))?"
    r"(?P<conv>[bBhHsScCdoxXeEfgGaAtT])"
)

# Wire fields from widget_export.rs that must pass through LocaleFormat or localizedLabel.
RAW_WIRE_PATTERNS = (
    (
        re.compile(r"\b\w+\.today\.(?:cost|tokens)\b"),
        "raw today.cost/tokens rendered without LocaleFormat",
    ),
    (
        re.compile(r"(?<!estimate\()\b(?:session|s)\.(?:cost|tokens)\b"),
        "raw session.cost/tokens rendered without LocaleFormat",
    ),
    (
        re.compile(r"\b(?:\w+\.)?outputRate\b"),
        "raw outputRate rendered without LocaleFormat.outputRate",
    ),
    (
        re.compile(r"\blimit\.label\b"),
        "raw limit.label rendered without localizedLabel",
    ),
)

# Safe wrappers/declarations scrubbed before running RAW_WIRE_PATTERNS.
SAFE_WIRE_PATTERNS = (
    re.compile(r"LocaleFormat\.(?:cost|tokens|outputRate)\([^)]*\)"),
    re.compile(r'\b(?:\w+\.today\.cost|(?:session|s)\.cost)\s*[!=]=\s*"—"'),
    re.compile(r"\bval\s+outputRate\s*:\s*String\b"),
)

# `estimate(cost)` in Screens.kt wraps session cost; verify its body calls LocaleFormat.cost(cost).
ESTIMATE_FN_RE = re.compile(r"\bfun\s+estimate\s*\(\s*cost\s*:\s*String\s*\)\s*=(.*)")


def extract_placeholders(text: str) -> tuple[dict[int, str], list[str]]:
    """Return ({1-based position: conversion char}, [errors])."""
    errors: list[str] = []
    specs: dict[int, str] = {}
    positional_count = 0
    non_positional_count = 0
    auto_pos = 1
    i = 0
    while i < len(text):
        if text[i] != "%":
            i += 1
            continue
        if i + 1 < len(text) and text[i + 1] in ("%", "n"):
            i += 2
            continue
        m = FORMAT_SPEC_RE.match(text, i)
        if not m:
            errors.append(f"invalid or unescaped '%' at offset {i} in {text!r}")
            i += 1
            continue
        if m.group("pos"):
            pos = int(m.group("pos"))
            positional_count += 1
        else:
            pos = auto_pos
            auto_pos += 1
            non_positional_count += 1
        conv = m.group("conv")
        if pos in specs and specs[pos] != conv:
            errors.append(
                f"conflicting placeholder types at position {pos} in {text!r}: "
                f"{specs[pos]} vs {conv}"
            )
        specs[pos] = conv
        i = m.end()
    if len(specs) > 1 and non_positional_count > 0:
        errors.append(
            f"multiple format placeholders must use positional indices (e.g. %1$s) in {text!r}"
        )
    return specs, errors


def has_unescaped_apostrophe(text: str) -> bool:
    """Android XML resources require apostrophes to be escaped (\\') unless quoted."""
    stripped = text.strip()
    if len(stripped) >= 2 and stripped[0] == '"' and stripped[-1] == '"':
        return False
    i = 0
    while i < len(text):
        if text[i] == "\\":
            i += 2
            continue
        if text[i] == "'":
            return True
        i += 1
    return False


def parse_strings_xml(
    path: Path,
) -> tuple[dict[str, tuple[bool, str, bool]], dict[str, dict[str, str]], list[str]]:
    """Return (strings {name: (translatable, text, formatted)}, plurals {name: {qty: text}}, errors)."""
    errors: list[str] = []
    strings: dict[str, tuple[bool, str, bool]] = {}
    plurals: dict[str, dict[str, str]] = {}

    if not path.is_file():
        return strings, plurals, [f"missing resource file: {path}"]

    try:
        root = ET.parse(path).getroot()
    except ET.ParseError as exc:
        return strings, plurals, [f"{path}: invalid XML: {exc}"]

    if root.tag != "resources":
        errors.append(f"{path}: root tag must be <resources>, got <{root.tag}>")
        return strings, plurals, errors

    for child in root:
        if child.tag == "string":
            name = child.attrib.get("name", "").strip()
            if not name:
                errors.append(f"{path}: <string> missing name attribute")
                continue
            if name in strings:
                errors.append(f"{path}: duplicate <string name={name!r}>")
                continue
            translatable = child.attrib.get("translatable", "true").lower() != "false"
            formatted = child.attrib.get("formatted", "true").lower() != "false"
            text = "".join(child.itertext())
            if not text.strip():
                errors.append(f"{path}: <string name={name!r}> is empty")
            if has_unescaped_apostrophe(text):
                errors.append(f"{path}: <string name={name!r}> has unescaped apostrophe in {text!r}")
            strings[name] = (translatable, text, formatted)
        elif child.tag == "plurals":
            name = child.attrib.get("name", "").strip()
            if not name:
                errors.append(f"{path}: <plurals> missing name attribute")
                continue
            if name in plurals:
                errors.append(f"{path}: duplicate <plurals name={name!r}>")
                continue
            items: dict[str, str] = {}
            for item in child:
                if item.tag != "item":
                    continue
                qty = item.attrib.get("quantity", "").strip()
                if not qty:
                    errors.append(f"{path}: <plurals name={name!r}> has <item> missing quantity")
                    continue
                if qty in items:
                    errors.append(f"{path}: <plurals name={name!r}> has duplicate quantity {qty!r}")
                    continue
                text = "".join(item.itertext())
                if not text.strip():
                    errors.append(f"{path}: <plurals name={name!r}> [{qty}] is empty")
                if has_unescaped_apostrophe(text):
                    errors.append(
                        f"{path}: <plurals name={name!r}> [{qty}] has unescaped apostrophe in {text!r}"
                    )
                items[qty] = text
            if not items:
                errors.append(f"{path}: <plurals name={name!r}> has no <item> entries")
            plurals[name] = items

    return strings, plurals, errors


def check_xml_catalogs(
    res_dir: Path,
) -> tuple[dict[str, tuple[bool, str, bool]], dict[str, dict[str, str]], list[str]]:
    errors: list[str] = []
    en_path = res_dir / "values/strings.xml"
    en_strings, en_plurals, e = parse_strings_xml(en_path)
    errors.extend(e)

    en_string_specs: dict[str, dict[int, str]] = {}
    for name, (translatable, text, formatted) in sorted(en_strings.items()):
        if not formatted:
            en_string_specs[name] = {}
            continue
        specs, ph_errors = extract_placeholders(text)
        for err in ph_errors:
            errors.append(f"{en_path}: string {name!r} [en]: {err}")
        en_string_specs[name] = specs

    en_plural_specs: dict[str, dict[int, str]] = {}
    for name, items in sorted(en_plurals.items()):
        missing_qty = REQUIRED_PLURAL_QUANTITIES["en"] - set(items)
        if missing_qty:
            errors.append(
                f"{en_path}: plurals {name!r} [en] missing quantities {sorted(missing_qty)}"
            )
        baseline: dict[int, str] | None = None
        for qty, text in sorted(items.items()):
            specs, ph_errors = extract_placeholders(text)
            for err in ph_errors:
                errors.append(f"{en_path}: plurals {name!r} [en.{qty}]: {err}")
            if baseline is None:
                baseline = specs
            elif specs != baseline:
                errors.append(
                    f"{en_path}: plurals {name!r} [en.{qty}] placeholders {specs} "
                    f"differ from baseline {baseline}"
                )
        en_plural_specs[name] = baseline or {}

    translatable_keys = {k for k, (translatable, _, _) in en_strings.items() if translatable}
    non_translatable_keys = set(en_strings) - translatable_keys

    for lang, folder in REQUIRED_LOCALES[1:]:
        loc_path = res_dir / folder / "strings.xml"
        loc_strings, loc_plurals, e = parse_strings_xml(loc_path)
        errors.extend(e)
        if not loc_path.is_file():
            continue

        for key in sorted(translatable_keys - set(loc_strings)):
            errors.append(f"{loc_path}: missing string {key!r} for {lang!r}")
        for key in sorted(set(loc_strings) & non_translatable_keys):
            errors.append(
                f"{loc_path}: string {key!r} is translatable=\"false\" in values/strings.xml "
                f"and must not be translated in {lang!r}"
            )
        for key in sorted(set(loc_strings) - set(en_strings)):
            errors.append(f"{loc_path}: extra string {key!r} not present in values/strings.xml")

        for key in sorted(translatable_keys & set(loc_strings)):
            _, text, formatted = loc_strings[key]
            if not formatted or not en_strings[key][2]:
                continue
            specs, ph_errors = extract_placeholders(text)
            for err in ph_errors:
                errors.append(f"{loc_path}: string {key!r} [{lang}]: {err}")
            if specs != en_string_specs[key]:
                errors.append(
                    f"{loc_path}: string {key!r} [{lang}] placeholders {specs} "
                    f"do not match English {en_string_specs[key]} (value={text!r})"
                )

        for key in sorted(set(en_plurals) - set(loc_plurals)):
            errors.append(f"{loc_path}: missing plurals {key!r} for {lang!r}")
        for key in sorted(set(loc_plurals) - set(en_plurals)):
            errors.append(f"{loc_path}: extra plurals {key!r} not present in values/strings.xml")

        for key in sorted(set(en_plurals) & set(loc_plurals)):
            items = loc_plurals[key]
            missing_qty = REQUIRED_PLURAL_QUANTITIES[lang] - set(items)
            if missing_qty:
                errors.append(
                    f"{loc_path}: plurals {key!r} [{lang}] missing quantities {sorted(missing_qty)}"
                )
            for qty, text in sorted(items.items()):
                specs, ph_errors = extract_placeholders(text)
                for err in ph_errors:
                    errors.append(f"{loc_path}: plurals {key!r} [{lang}.{qty}]: {err}")
                if specs != en_plural_specs[key]:
                    errors.append(
                        f"{loc_path}: plurals {key!r} [{lang}.{qty}] placeholders {specs} "
                        f"do not match English {en_plural_specs[key]} (value={text!r})"
                    )

    return en_strings, en_plurals, errors


def check_metadata(android_dir: Path) -> list[str]:
    errors: list[str] = []
    res_props = android_dir / "app/src/main/res/resources.properties"
    if not res_props.is_file():
        errors.append(f"missing {res_props}")
    else:
        props = res_props.read_text(encoding="utf-8")
        if not re.search(r"(?m)^unqualifiedResLocale\s*=\s*en\s*$", props):
            errors.append(f"{res_props}: must declare unqualifiedResLocale=en")

    gradle = android_dir / "app/build.gradle.kts"
    if not gradle.is_file():
        errors.append(f"missing {gradle}")
    else:
        gradle_text = gradle.read_text(encoding="utf-8")
        if not re.search(r"generateLocaleConfig\s*=\s*true", gradle_text):
            errors.append(f"{gradle}: androidResources must set generateLocaleConfig = true")

    return errors


def strip_kotlin_comments(source: str) -> str:
    """Replace // and /* */ comments with spaces/newlines while preserving line numbers."""
    out: list[str] = []
    i = 0
    n = len(source)
    in_string = False
    while i < n:
        ch = source[i]
        if in_string:
            out.append(ch)
            if ch == "\\" and i + 1 < n:
                out.append(source[i + 1])
                i += 2
                continue
            if ch == '"':
                in_string = False
            i += 1
            continue
        if ch == '"':
            in_string = True
            out.append(ch)
            i += 1
            continue
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            while i < n and source[i] != "\n":
                i += 1
            continue
        if ch == "/" and i + 1 < n and source[i + 1] == "*":
            i += 2
            while i + 1 < n and not (source[i] == "*" and source[i + 1] == "/"):
                if source[i] == "\n":
                    out.append("\n")
                i += 1
            i += 2
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def check_resource_references(
    app_src_dir: Path,
    en_strings: dict[str, tuple[bool, str, bool]],
    en_plurals: dict[str, dict[str, str]],
) -> tuple[int, list[str]]:
    errors: list[str] = []
    used_strings: set[str] = set()
    used_plurals: set[str] = set()
    ref_count = 0

    main_dir = app_src_dir / "main"
    for kt_file in sorted(main_dir.rglob("*.kt")):
        cleaned = strip_kotlin_comments(kt_file.read_text(encoding="utf-8"))
        for m in re.finditer(r"\bR\.string\.(\w+)\b", cleaned):
            key = m.group(1)
            ref_count += 1
            used_strings.add(key)
            if key not in en_strings:
                line_no = cleaned.count("\n", 0, m.start()) + 1
                errors.append(f"{kt_file}:{line_no}: unknown R.string.{key}")
        for m in re.finditer(r"\bR\.plurals\.(\w+)\b", cleaned):
            key = m.group(1)
            ref_count += 1
            used_plurals.add(key)
            if key not in en_plurals:
                line_no = cleaned.count("\n", 0, m.start()) + 1
                errors.append(f"{kt_file}:{line_no}: unknown R.plurals.{key}")

    for xml_file in sorted(main_dir.rglob("*.xml")):
        if xml_file.name == "strings.xml":
            continue
        content = xml_file.read_text(encoding="utf-8")
        for m in re.finditer(r"@string/(\w+)", content):
            key = m.group(1)
            ref_count += 1
            used_strings.add(key)
            if key not in en_strings:
                line_no = content.count("\n", 0, m.start()) + 1
                errors.append(f"{xml_file}:{line_no}: unknown @string/{key}")

    for unused in sorted(set(en_strings) - used_strings):
        errors.append(f"values/strings.xml: unused string resource {unused!r}")
    for unused in sorted(set(en_plurals) - used_plurals):
        errors.append(f"values/strings.xml: unused plurals resource {unused!r}")

    return ref_count, errors


def scrub_safe_wire_uses(line: str) -> str:
    scrubbed = line
    for pattern in SAFE_WIRE_PATTERNS:
        scrubbed = pattern.sub("", scrubbed)
    return scrubbed


def check_locale_formatting_usage(main_kt_dir: Path) -> list[str]:
    """Ensure LocaleFormat exists and raw wire fields are not rendered directly in UI code."""
    errors: list[str] = []
    formatter = main_kt_dir / "io/github/chengboonrong/agentpulse/LocaleFormat.kt"
    if not formatter.is_file():
        errors.append(f"missing formatter: {formatter}")

    for kt_file in sorted(main_kt_dir.rglob("*.kt")):
        if kt_file.name == "LocaleFormat.kt":
            continue
        cleaned = strip_kotlin_comments(kt_file.read_text(encoding="utf-8"))
        for line_no, line in enumerate(cleaned.splitlines(), start=1):
            est_match = ESTIMATE_FN_RE.search(line)
            if est_match and "LocaleFormat.cost(cost)" not in est_match.group(1):
                errors.append(
                    f"{kt_file}:{line_no}: estimate(cost) must format cost with LocaleFormat.cost(cost): {line.strip()}"
                )
            scrubbed = scrub_safe_wire_uses(line)
            for pattern, message in RAW_WIRE_PATTERNS:
                if pattern.search(scrubbed):
                    errors.append(f"{kt_file}:{line_no}: {message}: {line.strip()}")
    return errors


def main() -> int:
    android_dir = Path(__file__).resolve().parent
    app_src_dir = android_dir / "app/src"
    res_dir = app_src_dir / "main/res"
    main_kt_dir = app_src_dir / "main/kotlin"

    errors: list[str] = []

    en_strings, en_plurals, e = check_xml_catalogs(res_dir)
    errors.extend(e)

    errors.extend(check_metadata(android_dir))

    ref_count, e = check_resource_references(app_src_dir, en_strings, en_plurals)
    errors.extend(e)

    errors.extend(check_locale_formatting_usage(main_kt_dir))

    if errors:
        print("Android localization check FAILED:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    translatable_count = sum(1 for translatable, _, _ in en_strings.values() if translatable)
    print(
        f"Android localization check passed: "
        f"{ref_count} Kotlin/XML references verified across "
        f"{translatable_count} translatable strings ({len(en_strings)} total) "
        f"and {len(en_plurals)} plurals for {', '.join(lang for lang, _ in REQUIRED_LOCALES)}."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
