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
import sys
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
    "%lld%%",
}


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
        if swift_file.name == "Fixtures.swift":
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


def check_metadata(ios_dir: Path) -> list[str]:
    errors: list[str] = []
    project_yml = (ios_dir / "project.yml").read_text(encoding="utf-8")
    m = re.search(r"knownRegions:\s*\[([^\]]+)\]", project_yml)
    if not m:
        errors.append("ios/project.yml: missing knownRegions")
    else:
        regions = {r.strip() for r in m.group(1).split(",")}
        for lang in REQUIRED_LANGUAGES:
            if lang not in regions:
                errors.append(f"ios/project.yml: knownRegions missing {lang!r}")

    for plist_rel in (
        "App/Info.plist",
        "Widget/Info.plist",
        "Notifications/Info.plist",
        "WatchWidget/Info.plist",
    ):
        plist_path = ios_dir / plist_rel
        with plist_path.open("rb") as f:
            plist = plistlib.load(f)
        locs = set(plist.get("CFBundleLocalizations", []))
        for lang in REQUIRED_LANGUAGES:
            if lang not in locs:
                errors.append(
                    f"{plist_path}: CFBundleLocalizations missing {lang!r}"
                )

    info_catalog = json.loads(
        (ios_dir / "App/InfoPlist.xcstrings").read_text(encoding="utf-8")
    )
    info_strings = info_catalog.get("strings", {})
    for usage_key in re.findall(r"INFOPLIST_KEY_(NS\w+UsageDescription):", project_yml):
        if usage_key not in info_strings:
            errors.append(
                f"ios/App/InfoPlist.xcstrings: missing permission prompt {usage_key!r}"
            )
    return errors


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
    errors.extend(check_metadata(ios_dir))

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
