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
        self._picture = None
        self._in_language_nav = False
        self._in_language_current = False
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

    def handle_endtag(self, tag):
        if tag in ("script", "style", "title"):
            self._skip -= 1
        if tag == "picture":
            self._picture = None
        if tag == "nav" and self._in_language_nav:
            self._in_language_nav = False
        if self._in_language_current and tag in ("span", "a"):
            self._in_language_current = False

    def handle_data(self, data):
        if self._in_language_current:
            self.language_current.append(data)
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

    def test_quota_check_disclosure(self):
        # The only paragraph about agy names the release and has no unreleased wording.
        expected = {
            "en": (
                "In AgentPulse v0.0.20 for Mac, clicking <strong>Check quota</strong> under Usage "
                "runs the Antigravity CLI (<code>agy</code>) installed on your Mac, which contacts "
                "Google with its own sign-in and may start helpers configured for it, and "
                "AgentPulse keeps only the returned balances and reset times in memory."
            ),
            "zh-Hans": (
                "在 Mac 版 AgentPulse v0.0.20 中，点击“用量”中的<strong>查询额度</strong>"
                "会运行你 Mac 上已安装的 Antigravity CLI（<code>agy</code>），"
                "该命令会使用其自身的登录信息连接 Google，并可能启动为其配置的辅助程序，"
                "AgentPulse 只在内存中保留返回的剩余额度和重置时间。"
            ),
            "zh-Hant": (
                "在 Mac 版 AgentPulse v0.0.20 中，點按「用量」中的<strong>查詢額度</strong>"
                "會執行你 Mac 上已安裝的 Antigravity CLI（<code>agy</code>），"
                "此指令會使用其自身的登入資訊連線至 Google，並可能啟動為其設定的輔助程式，"
                "AgentPulse 只在記憶體中保留傳回的剩餘額度與重設時間。"
            ),
            "ja": (
                "Mac 版 AgentPulse v0.0.20 では、「使用量」の<strong>割り当てを確認</strong>"
                "をクリックすると Mac にインストール済みの Antigravity CLI（<code>agy</code>）"
                "が実行され、CLI は自身のサインインで Google に接続し、"
                "設定済みの補助プログラムを起動する場合があり、"
                "AgentPulse は返された残量とリセット時刻だけをメモリ内に保持します。"
            ),
            "ms": (
                "Dalam AgentPulse v0.0.20 untuk Mac, mengklik <strong>Semak kuota</strong> "
                "di bawah Penggunaan menjalankan CLI Antigravity (<code>agy</code>) yang dipasang "
                "pada Mac anda, yang menghubungi Google menggunakan log masuknya sendiri dan "
                "mungkin memulakan program bantuan yang dikonfigurasikan untuknya, dan "
                "AgentPulse hanya menyimpan baki serta masa tetapan semula yang dikembalikan "
                "dalam memori."
            ),
        }[self.lang]
        paragraphs = re.findall(r"<p>(.*?)</p>", self.privacy_html, re.S)
        self.assertEqual([p for p in paragraphs if "agy" in p], [expected])

    def test_relay_disclosures(self):
        # Both pages cover parallel delivery, optional push metadata and offline removal.
        direct, urgency, offline, once, idle = {
            "en": ("still tries", "urgency", "offline", "one-time attempt", "30 days of inactivity"),
            "zh-Hans": ("仍会尝试", "紧急程度", "离线", "尝试一次", "30 天无活动"),
            "zh-Hant": ("仍會嘗試", "緊急程度", "離線", "嘗試一次", "30 天沒有活動"),
            "ja": ("リレーにも", "緊急度", "オフライン", "一度だけ", "30 日後"),
            "ms": ("masih cuba", "tahap kesegeraan", "luar talian",
                   "sekali sahaja", "30 hari tanpa aktiviti"),
        }[self.lang]
        policy = "".join(self.privacy_page.text)
        for term in (direct, "APNs", urgency, offline):
            self.assertIn(term, self.visible_text)
            self.assertIn(term, policy)
        for term in ("v0.0.18", once, idle):
            self.assertIn(term, policy)

    def test_offline_unpairing_by_platform(self):
        mac, mobile, stale = {
            "en": (
                "If you unpair while offline, AgentPulse v0.0.19 for Mac saves the relay deletion "
                "request and retries it while the app is running.",
                "The iOS and Android code on main also retries these requests, "
                "but this change is unreleased.",
                "The unreleased code on main",
            ),
            "zh-Hans": (
                "离线解除配对时，Mac 版 AgentPulse v0.0.19 "
                "会保存发给中继的删除请求，并在应用运行时重试。",
                "main 分支上的 iOS 和 Android 代码也会重试这些请求，但此功能尚未发布。",
                "尚未发布的 main 分支代码",
            ),
            "zh-Hant": (
                "離線解除配對時，Mac 版 AgentPulse v0.0.19 "
                "會儲存傳給中繼的刪除請求，並在應用程式執行時重試。",
                "main 分支上的 iOS 和 Android 程式碼也會重試這些請求，但此功能尚未發布。",
                "尚未發布的 main 分支程式碼",
            ),
            "ja": (
                "オフラインでペアリングを解除すると、Mac 版 AgentPulse v0.0.19 "
                "はリレーへの削除リクエストを保存し、アプリの実行中に再試行します。",
                "main ブランチの iOS 版と Android 版のコードでも再試行しますが、"
                "この機能は未リリースです。",
                "未リリースの main ブランチ",
            ),
            "ms": (
                "Jika anda memutuskan pasangan semasa di luar talian, AgentPulse v0.0.19 "
                "untuk Mac menyimpan permintaan pemadaman untuk geganti dan mencubanya "
                "semula semasa aplikasi berjalan.",
                "Kod iOS dan Android pada cabang main juga mencuba semula permintaan ini, "
                "tetapi fungsi ini belum dikeluarkan.",
                "Kod pada cabang main yang belum dikeluarkan",
            ),
        }[self.lang]
        policy = " ".join("".join(self.privacy_page.text).split())
        self.assertIn(mac, policy)
        self.assertIn(mobile, policy)
        self.assertNotIn(stale, policy)

    def test_demo_matches_language_and_loads_on_demand(self):
        video, = self.page.videos
        for key, extension in (("src", "mp4"), ("poster", "png")):
            self.assertEqual(Path(video[key]).name, f"agentpulse-{self.demo_lang}.{extension}")
        self.assertIn((video["src"], ["watch"]), self.page.anchors)
        self.assertEqual(video["preload"], "none")
        self.assertNotIn("autoplay", video)
        self.assertIn("controls", video)

    def test_hero_install_command_matches_readme(self):
        filename = "README.md" if self.lang == "en" else f"README.{self.lang}.md"
        readme = (SITE.parent / filename).read_text()
        command = "brew install --cask chengboonrong/tap/agentpulse"
        self.assertIn(f"### Homebrew\n\n```sh\n{command}\n```", readme)
        self.assertIn("`brew upgrade --cask chengboonrong/tap/agentpulse`", readme)
        self.assertIn("`brew upgrade --cask chengboonrong/agentpulse/agentpulse`", readme)
        hero = self.html.split("</header>", 1)[0]
        self.assertIn(f'<code id="install-command">{command}</code>', hero)
        self.assertRegex(readme, r"### Shell\n\n```sh\ncurl [^\n]+ &&\n +sh install-agentpulse\.sh\n```")
        repo = "https://github.com/chengboonrong/agentpulse"
        url = repo if self.lang == "en" else f"{repo}/blob/main/{filename}"
        self.assertIn(f'href="{url}#shell"', hero)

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
