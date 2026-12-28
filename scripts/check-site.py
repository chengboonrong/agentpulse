#!/usr/bin/env python3
"""Checks the landing page in site/ follows its rules (see the landing-page spec).

Run: python3 scripts/check-site.py
"""
import re
import unittest
from html.parser import HTMLParser
from pathlib import Path

SITE = Path(__file__).resolve().parent.parent / "site"
ORIGIN = "https://agentpulse.snitco.com"
DMG = "https://github.com/chengboonrong/agentpulse/releases/latest/download/AgentPulse.dmg"
EXPECTED = ["cats", "answers", "menubar", "iphone", "private", "agents", "download"]
EXPECTED_AGENTS = [
    "Claude Code",
    "Codex CLI",
    "OpenCode",
    "Grok CLI",
    "Qwen Code",
    "Gemini CLI",
    "GitHub Copilot CLI",
    "Goose",
]
# Fill in when Apple approves the iPhone app; until then test_app_store_link fails on purpose.
APP_STORE = re.compile(r"^https://apps\.apple\.com/app/(?:[a-z0-9-]+/)?id\d+$")
REDUCED = "(prefers-reduced-motion: reduce)"
LOCALES = {
    "en": SITE,
    "zh-Hans": SITE / "zh",
    "zh-Hant": SITE / "zh-hant",
    "ja": SITE / "ja",
    "ms": SITE / "ms",
}


def locale_url(directory, filename=""):
    rel = directory.relative_to(SITE)
    prefix = "" if rel == Path(".") else f"{rel.as_posix()}/"
    return f"{ORIGIN}/{prefix}{filename}"


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.refs = []        # (tag, url) of resources the page loads or links to locally
        self.loads = []       # urls the browser fetches on page load
        self.anchors = []     # (href, classes)
        self.videos = []
        self.section_ids = []
        self.sprites = []     # (img src, [reduced-motion source srcsets] of its picture)
        self.text = []
        self.html_lang = None
        self.canonical = None
        self.alternates = {}
        self.language_links = {}
        self.language_current = []
        self.agent_pills = []
        self.table_rows = []
        self._picture = None
        self._in_language_nav = False
        self._in_language_current = False
        self._in_pills = False
        self._pill_text = None
        self._in_tbody = False
        self._in_row_th = False
        self._row_header = None
        self._row_tags = []
        self._skip = 0

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == "html" and a.get("lang"):
            self.html_lang = a["lang"]
        if tag in ("script", "style", "title"):
            self._skip += 1
        if tag == "nav" and "language" in (a.get("class") or "").split():
            self._in_language_nav = True
        if self._in_language_nav and a.get("aria-current") == "page":
            self._in_language_current = True
        if tag == "script" and a.get("src"):
            self.loads.append(a["src"])
            self.refs.append(a["src"])
        if tag == "picture":
            self._picture = []
        if tag == "video":
            self.videos.append(a)
            self.refs.extend([a["src"], a["poster"]])
            self.loads.extend([a["src"], a["poster"]])
        if tag == "img" and a.get("src"):
            self.refs.append(a["src"])
            self.loads.append(a["src"])
            if self._picture is not None:
                self.sprites.append((a["src"], self._picture))
            else:
                self.sprites.append((a["src"], []))
        if tag == "source" and a.get("srcset"):
            urls = [part.strip().split()[0] for part in a["srcset"].split(",") if part.strip()]
            self.refs += urls
            self.loads += urls
            if self._picture is not None and a.get("media", "").strip() == REDUCED:
                self._picture += urls
        if tag == "link" and a.get("href"):
            self.refs.append(a["href"])
            rels = set((a.get("rel") or "").split())
            if rels & {"stylesheet", "icon", "apple-touch-icon", "preload"}:
                self.loads.append(a["href"])
            if "canonical" in rels:
                self.canonical = a["href"]
            if "alternate" in rels and a.get("hreflang"):
                self.alternates[a["hreflang"]] = a["href"]
        if tag == "a" and a.get("href"):
            self.anchors.append((a["href"], (a.get("class") or "").split()))
            self.refs.append(a["href"])
            if self._in_language_nav and a.get("hreflang"):
                self.language_links[a["hreflang"]] = a["href"]
        if tag == "section" and a.get("id"):
            self.section_ids.append(a["id"])
        if tag == "ul" and "pills" in (a.get("class") or "").split():
            self._in_pills = True
        if self._in_pills and tag == "li":
            self._pill_text = []
        if tag == "tbody":
            self._in_tbody = True
        if self._in_tbody and tag == "tr":
            self._row_header = []
            self._row_tags = []
        if self._in_tbody and tag == "th":
            self._in_row_th = True
        if self._in_tbody and tag == "span":
            classes = (a.get("class") or "").split()
            if "tag" in classes:
                self._row_tags.extend(c for c in classes if c != "tag")

    def handle_endtag(self, tag):
        if tag in ("script", "style", "title"):
            self._skip -= 1
        if tag == "picture":
            self._picture = None
        if tag == "nav" and self._in_language_nav:
            self._in_language_nav = False
        if self._in_language_current and tag in ("span", "a"):
            self._in_language_current = False
        if self._in_pills and tag == "li" and self._pill_text is not None:
            self.agent_pills.append(" ".join("".join(self._pill_text).split()))
            self._pill_text = None
        if self._in_pills and tag == "ul":
            self._in_pills = False
        if self._in_tbody and tag == "th":
            self._in_row_th = False
        if self._in_tbody and tag == "tr" and self._row_header is not None:
            self.table_rows.append((" ".join("".join(self._row_header).split()), self._row_tags))
            self._row_header = None
            self._row_tags = []
        if tag == "tbody":
            self._in_tbody = False

    def handle_data(self, data):
        if self._in_language_current:
            self.language_current.append(data)
        if self._pill_text is not None:
            self._pill_text.append(data)
        if self._in_row_th and self._row_header is not None:
            self._row_header.append(data)
        if not self._skip:
            self.text.append(data)


def is_local(url):
    return not re.match(r"^(https?:|mailto:|#|//)", url)


def is_apng(path):
    data = path.read_bytes()
    return data[:8] == b"\x89PNG\r\n\x1a\n" and b"acTL" in data[: data.find(b"IDAT")]


def luminance(hex_colour):
    h = hex_colour.lstrip("#")
    if len(h) == 3:
        h = "".join(c * 2 for c in h)
    def chan(v):
        v /= 255
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = (chan(int(h[i:i + 2], 16)) for i in (0, 2, 4))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    la, lb = sorted((luminance(a), luminance(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)


def token_blocks(css):
    """The light :root block and the :root block inside the dark-scheme media query."""
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    light = re.search(r"(?<![\w-]):root\s*\{([^}]*)\}", css)
    dark_media = re.search(r"@media\s*\(prefers-color-scheme:\s*dark\)\s*\{\s*:root\s*\{([^}]*)\}", css)
    blocks = {}
    for name, m in (("light", light), ("dark", dark_media)):
        if m:
            blocks[name] = dict(re.findall(r"--([\w-]+)\s*:\s*(#[0-9A-Fa-f]{3,6})\b", m.group(1)))
    return blocks


class SiteRules(unittest.TestCase):
    directory = SITE
    lang = "en"
    demo_lang = "en"

    @classmethod
    def setUpClass(cls):
        cls.html = (cls.directory / "index.html").read_text()
        cls.page = Page()
        cls.page.feed(cls.html)
        cls.visible_text = re.sub(r"\s+", " ", " ".join(cls.page.text))
        cls.css = (SITE / "style.css").read_text()
        cls.privacy_html = (cls.directory / "privacy.html").read_text()
        cls.privacy_page = Page()
        cls.privacy_page.feed(cls.privacy_html)

    def test_local_references_exist(self):
        missing = sorted({u for u in self.page.refs if is_local(u)
                          and not (self.directory / u.split("#")[0].split("?")[0]).exists()})
        self.assertEqual(missing, [])

    def test_no_third_party_requests(self):
        external = [u for u in self.page.loads if not is_local(u)]
        self.assertEqual(external, [])

    def test_html_lang_and_alternates(self):
        self.assertEqual(self.page.html_lang, self.lang)
        self.assertEqual(self.page.canonical, locale_url(self.directory))
        expected_alternates = {code: locale_url(d) for code, d in LOCALES.items()}
        expected_alternates["x-default"] = locale_url(SITE)
        self.assertEqual(self.page.alternates, expected_alternates)

    def test_language_switcher_links_all_locales(self):
        self.assertTrue("".join(self.page.language_current).strip())
        expected_others = {code: d for code, d in LOCALES.items() if code != self.lang}
        self.assertEqual(set(self.page.language_links), set(expected_others))
        for code, target_dir in expected_others.items():
            resolved = (self.directory / self.page.language_links[code]).resolve()
            self.assertEqual(resolved, target_dir.resolve())
            self.assertTrue((resolved / "index.html").is_file())

    def test_privacy_page_links_and_rules(self):
        self.assertIn("privacy.html", [h for h, _ in self.page.anchors])
        self.assertEqual(self.privacy_page.html_lang, self.lang)
        self.assertEqual(self.privacy_page.canonical, locale_url(self.directory, "privacy.html"))
        expected_alternates = {code: locale_url(d, "privacy.html") for code, d in LOCALES.items()}
        expected_alternates["x-default"] = locale_url(SITE, "privacy.html")
        self.assertEqual(self.privacy_page.alternates, expected_alternates)

        missing = sorted({u for u in self.privacy_page.refs if is_local(u)
                          and not (self.directory / u.split("#")[0].split("?")[0]).exists()})
        self.assertEqual(missing, [])
        external = [u for u in self.privacy_page.loads if not is_local(u)]
        self.assertEqual(external, [])

        self.assertTrue("".join(self.privacy_page.language_current).strip())
        expected_others = {code: d for code, d in LOCALES.items() if code != self.lang}
        self.assertEqual(set(self.privacy_page.language_links), set(expected_others))
        for code, target_dir in expected_others.items():
            resolved = (self.directory / self.privacy_page.language_links[code]).resolve()
            self.assertEqual(resolved, (target_dir / "privacy.html").resolve())
            self.assertTrue(resolved.is_file())
        self.assertIn("./", [h for h, _ in self.privacy_page.anchors])

    def test_relay_disclosures(self):
        # Both pages cover parallel delivery, optional push metadata and offline removal.
        direct, urgency, offline, once, idle, unreleased = {
            "en": ("still tries", "urgency", "offline", "one-time attempt", "30 days of inactivity", "unreleased"),
            "zh-Hans": ("仍会尝试", "紧急程度", "离线", "尝试一次", "30 天无活动", "尚未发布"),
            "zh-Hant": ("仍會嘗試", "緊急程度", "離線", "嘗試一次", "30 天沒有活動", "尚未發布"),
            "ja": ("リレーにも", "緊急度", "オフライン", "一度だけ", "30 日後", "未リリース"),
            "ms": ("masih cuba", "tahap kesegeraan", "luar talian",
                   "sekali sahaja", "30 hari tanpa aktiviti", "belum dikeluarkan"),
        }[self.lang]
        policy = "".join(self.privacy_page.text)
        for term in (direct, "APNs", urgency, offline):
            self.assertIn(term, self.visible_text)
            self.assertIn(term, policy)
        for term in ("v0.0.18", once, idle, unreleased):
            self.assertIn(term, policy)
        self.assertRegex(policy, r"\bmain\b")

    def test_demo_matches_language_and_loads_on_demand(self):
        video, = self.page.videos
        for key, extension in (("src", "mp4"), ("poster", "png")):
            self.assertEqual(Path(video[key]).name, f"agentpulse-{self.demo_lang}.{extension}")
        self.assertIn((video["src"], ["watch"]), self.page.anchors)
        self.assertEqual(video["preload"], "none")
        self.assertNotIn("autoplay", video)
        self.assertIn("controls", video)

    def test_hero_install_command_matches_readme(self):
        readme = (SITE.parent / "README.md").read_text()
        command = re.search(r"^curl [^\n]+ &&\n +sh install-agentpulse\.sh$", readme, re.M)
        self.assertIsNotNone(command)
        hero = Page()
        hero.feed(self.html.split("</header>", 1)[0])
        self.assertIn(" ".join(command[0].split()), " ".join(" ".join(hero.text).split()))

    def test_download_buttons_are_one_click(self):
        hrefs = [h for h, classes in self.page.anchors if "download" in classes]
        self.assertGreaterEqual(len(hrefs), 2)
        self.assertTrue(all(h == DMG for h in hrefs), hrefs)

    def test_app_store_link(self):
        hrefs = [h for h, classes in self.page.anchors if "appstore" in classes]
        self.assertGreaterEqual(len(hrefs), 1)
        self.assertTrue(all(APP_STORE.match(h) for h in hrefs), hrefs)

    def test_no_version_number(self):
        self.assertIsNone(re.search(r"\bv?\d+\.\d+\.\d+\b", self.visible_text))

    def test_every_animated_sprite_has_a_still(self):
        unguarded = []
        for src, stills in self.page.sprites:
            path = self.directory / src
            if path.exists() and is_apng(path):
                if not any((self.directory / s).exists() and not is_apng(self.directory / s) for s in stills):
                    unguarded.append(src)
        self.assertEqual(unguarded, [])

    def test_sections_in_order(self):
        self.assertEqual([i for i in self.page.section_ids if i in EXPECTED], EXPECTED)

    def test_supported_agents_listed(self):
        self.assertEqual(self.page.agent_pills, EXPECTED_AGENTS)

    def test_history_only_agents_not_tagged_measured(self):
        copilot_rows = [tags for header, tags in self.page.table_rows if "GitHub Copilot CLI" in header]
        goose_rows = [tags for header, tags in self.page.table_rows if "Goose" in header]
        self.assertEqual(copilot_rows, [["estimated"]])
        self.assertEqual(goose_rows, [["estimated"]])

    def test_cpu_claim(self):
        # docs/roadmap.md "Measured results": the collector rows, never the 1.5% whole-app row.
        self.assertIn("13 MB", self.visible_text)
        self.assertIn("1.56%", self.visible_text)
        self.assertNotIn("1.5%", self.visible_text)

    def test_network_claim_is_qualified(self):
        # Only the automatic update check runs on its own; Check Now and pairing make more.
        self.assertNotIn("One network request", self.visible_text)

    def test_text_tokens_meet_contrast(self):
        blocks = token_blocks(self.css)
        self.assertEqual(sorted(blocks), ["dark", "light"])
        failures = []
        for name, t in blocks.items():
            for fg, bg in [("ink", "ground"), ("ink", "card"), ("muted", "ground"),
                           ("muted", "card"), ("link", "ground"), ("link", "card")]:
                if fg not in t or bg not in t:
                    failures.append(f"{name}: --{fg} or --{bg} missing")
                    continue
                ratio = contrast(t[fg], t[bg])
                if ratio < 4.5:
                    failures.append(f"{name}: --{fg} on --{bg} is {ratio:.2f}:1")
        self.assertEqual(failures, [])


class ChineseSiteRules(SiteRules):
    directory = SITE / "zh"
    lang = "zh-Hans"
    demo_lang = "zh"


class TraditionalChineseSiteRules(SiteRules):
    directory = SITE / "zh-hant"
    lang = "zh-Hant"
    demo_lang = "en"


class JapaneseSiteRules(SiteRules):
    directory = SITE / "ja"
    lang = "ja"
    demo_lang = "en"


class MalaySiteRules(SiteRules):
    directory = SITE / "ms"
    lang = "ms"
    demo_lang = "en"


if __name__ == "__main__":
    unittest.main()
