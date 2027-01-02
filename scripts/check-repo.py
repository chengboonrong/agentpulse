#!/usr/bin/env python3
"""Checks the rules that span files no compiler or test suite reads together.

Run: python3 scripts/check-repo.py
"""
import json
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Which workspace crates each crate may use. The window (app) is the only one that knows
# GPUI, so collectors stay testable with no window.
CRATES = {
    "core": set(),
    "platform-macos": set(),
    "cost": {"core"},
    "process": {"core"},
    "storage": {"core"},
    "animation": {"core"},
    "telemetry": {"core", "process"},
    "app": {"core", "telemetry", "cost", "process", "storage", "animation", "platform-macos"},
}
ONLY_IN = {"gpui": {"app"}, "gpui_platform": {"app"}, "rusqlite": {"storage", "telemetry"}}
# One collector thread and a channel, no async runtime. Requests go through
# agentpulse-platform-macos's NSURLSession, which sends no cookies and keeps no cache.
# sysinfo 0.40 kept an idle process's last CPU reading and took 24 ms a sample; libproc
# reads zero and takes 3 ms.
BANNED = {"tokio", "async-std", "smol", "reqwest", "hyper", "ureq", "isahc", "curl", "sysinfo"}


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def packages():
    out = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=ROOT, capture_output=True, check=True)
    return json.loads(out.stdout)["packages"]


def dependencies():
    """Crate name: the packages it depends on, in any table or under any alias, without dev-dependencies."""
    return {
        p["name"].removeprefix("agentpulse-"): {d["name"] for d in p["dependencies"] if d["kind"] != "dev"}
        for p in packages()
    }


def rgb(text):
    return [h.upper()[-6:] for h in re.findall(r"0x([0-9A-Fa-f]{6,8})", text)]


class Crates(unittest.TestCase):
    def test_layers(self):
        crates = dependencies()
        self.assertEqual(set(crates), set(CRATES), "add a new crate to CRATES")
        for name, deps in crates.items():
            allowed = CRATES[name]
            internal = {d.removeprefix("agentpulse-") for d in deps if d.startswith("agentpulse-")}
            with self.subTest(crate=name):
                self.assertLessEqual(internal, allowed)
                self.assertFalse(deps & BANNED)
                for dep, users in ONLY_IN.items():
                    self.assertTrue(dep not in deps or name in users, f"{dep} in {name}")

    def test_gpui_is_one_exact_commit(self):
        pins = {str(d["source"]) for p in packages() for d in p["dependencies"] if d["name"] in ("gpui", "gpui_platform")}
        self.assertEqual(len(pins), 1, pins)
        self.assertRegex(pins.pop(), r"\?rev=[0-9a-f]{40}$")


class Colours(unittest.TestCase):
    """The Mac, iPhone and Android apps draw one design from three token lists."""

    # Swift name: (Kotlin name, Mac name). The Mac's muted is darker, for its sidebar.
    TOKENS = {
        "ground": ("ground", "window"), "ink": ("ink", "text"), "muted": ("muted", None),
        "card": ("card", "card"), "border": ("border", "border"), "pill": ("pill", "pill"),
        "chip": ("chip", "chip"), "bubble": ("bubble", "bubble"),
        "skyBorder": ("skyBorder", "sky_border"), "removeFill": ("removeBg", "remove_bg"),
    }
    DOTS = {"Waiting": ("needs", "dot_need"), "Active": ("working", "dot_work"), None: ("idle", "dot_idle")}
    SKY = [("skyTop", "sky_top"), ("skyMid", "sky_mid"), ("skyBot", "sky_bot")]

    def test_tokens_match(self):
        swift = read("ios/App/Theme.swift")
        kotlin = read("android/app/src/main/kotlin/io/github/chengboonrong/agentpulse/Design.kt")
        rust = read("crates/agentpulse-app/src/ui.rs")
        ios = {n: rgb(re.search(rf"static let {n} = Color\((.*?)\)", swift)[1]) for n in self.TOKENS}
        ios |= {n: rgb(re.search(rf'{f"case .{n}." if n else "default"}: Color\((.*?)\)', swift)[1]) for n in self.DOTS}
        sky = [rgb(c) for c in re.findall(r"\.init\(color: Color\((.*?)\)", swift)]
        self.assertEqual(len(sky), 3)
        ios |= {k: c for (k, _), c in zip(self.SKY, sky)}
        names = self.TOKENS | self.DOTS | {k: (k, m) for k, m in self.SKY}
        for mode, (k_name, r_name) in enumerate([("Light", "LIGHT"), ("Dark", "DARK")]):
            k = re.search(rf"val {k_name} = Tokens\((.*?)\n\)", kotlin, re.S)[1]
            r = re.search(rf"const {r_name}: Theme = Theme \{{(.*?)\n\}};", rust, re.S)[1]
            for name, (kt, mac) in names.items():
                with self.subTest(mode=k_name, token=name or "idle"):
                    want = ios[name][mode]
                    self.assertEqual(rgb(re.search(rf"\b{kt} = Color\((\w+)\)", k)[1]), [want], "Android")
                    if mac:
                        self.assertEqual(rgb(re.search(rf"\b{mac}: (\w+),", r)[1]), [want], "Mac")

    def test_model_badges_match(self):
        def tints(path, start, end):
            body = read(path).split(start, 1)[1].split(end, 1)[0]
            return list(dict.fromkeys(rgb(body)))

        ios = tints("ios/App/Theme.swift", "static func badge(", "\n    }\n")
        kotlin = "android/app/src/main/kotlin/io/github/chengboonrong/agentpulse/Design.kt"
        self.assertEqual(len(ios), 5)
        self.assertEqual(tints(kotlin, "fun badgeTint(", "\n}\n"), ios)
        self.assertEqual(tints("crates/agentpulse-app/src/ui.rs", "fn model_badge(", "\n    }\n"), ios)


class DiskImage(unittest.TestCase):
    def test_the_art_and_the_finder_layout_agree(self):
        art, layout = read("macos/dmg/render-background.swift"), read("macos/dmg/make-ds-store.sh")
        size = re.search(r"let size = CGSize\(width: (\d+), height: (\d+)\)", art).groups()
        x0, y0, x1, y1 = map(int, re.search(r"set bounds of w to \{(\d+), (\d+), (\d+), (\d+)\}", layout).groups())
        self.assertEqual(tuple(map(int, size)), (x1 - x0, y1 - y0))
        for name, item in [("app", "AgentPulse.app"), ("apps", "Applications")]:
            point = re.search(rf"let {name} = CGPoint\(x: (\d+), y: (\d+)\)", art).groups()
            placed = re.search(rf'position of item "{item}" of d to \{{(\d+), (\d+)\}}', layout).groups()
            self.assertEqual(point, placed, item)


class Workflows(unittest.TestCase):
    def test_homebrew_sync_requires_every_ci_check(self):
        """scripts/sync_homebrew.py merges on these names; a renamed job would stall it."""
        jobs = re.split(r"^  (?=[\w-]+:\s*$)", read(".github/workflows/ci.yml").split("\njobs:\n")[1], flags=re.M)
        names = set()
        for job in filter(str.strip, jobs):
            named = re.search(r"^    name: (.+)$", job, re.M)
            names.add(named[1] if named else job.split(":")[0])
        wanted = set(re.findall(r'"([^"]+)"', re.search(r"REQUIRED_CHECKS = \{(.*?)\}", read("scripts/sync_homebrew.py"), re.S)[1]))
        # `changes` only decides whether the iOS jobs run.
        self.assertEqual(names - {"changes"}, wanted, "make REQUIRED_CHECKS in scripts/sync_homebrew.py "
                         "list every CI job, then update main's protection and reinstall the sync (macos/README.md)")

    def test_every_check_script_runs_in_ci(self):
        ci = "".join(read(p) for p in [".github/workflows/ci.yml", ".github/workflows/site.yml", "scripts/ci-ios.sh"])
        scripts = [p for g in ("scripts/check-*.py", "scripts/test_*.py", "scripts/*-test.sh", "*/check-*.py") for p in ROOT.glob(g)]
        self.assertGreater(len(scripts), 4)
        for p in scripts:
            path = str(p.relative_to(ROOT))
            runs = rf"^\s*(?:- )?(?:run: )?(?:python3 |bash )?{re.escape(path)}\s*$"
            self.assertTrue(re.search(runs, ci, re.M), f"no workflow runs {path}")


def anchors(text):
    """GitHub's anchors in a document: headings, numbered when repeated, and HTML ids."""
    found, seen = set(re.findall(r"""<[^>]*\b(?:id|name)=["']([^"']+)""", text)), {}
    for heading in re.findall(r"^#+ (.+)$", text, re.M):
        heading = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading).strip().lower()
        slug = re.sub(r"[^\w\- ]", "", heading).replace(" ", "-")
        n = seen[slug] = seen.get(slug, -1) + 1
        found.add(f"{slug}-{n}" if n else slug)
    return found


class References(unittest.TestCase):
    """A document that is moved, deleted or retitled leaves no link or comment behind."""

    @classmethod
    def setUpClass(cls):
        out = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, text=True, check=True)
        cls.files = {f for f in out.stdout.split("\0") if f and (ROOT / f).is_file()}

    def test_markdown_links(self):
        for doc in sorted(f for f in self.files if f.endswith(".md")):
            text = re.sub(r"^```.*?^```", "", read(doc), flags=re.M | re.S)
            for target in re.findall(r"\]\((?!https?:|mailto:)([^)\s]+)(?:\s[^)]*)?\)", text):
                path, _, anchor = target.partition("#")
                file = ((ROOT / doc).parent / path).resolve() if path else ROOT / doc
                with self.subTest(doc=doc, link=target):
                    self.assertTrue(file.exists(), "no such file")
                    if anchor and file.suffix == ".md":
                        body = re.sub(r"^```.*?^```", "", file.read_text(encoding="utf-8"), flags=re.M | re.S)
                        self.assertIn(anchor, anchors(body))

    def test_documents_named_in_code(self):
        """Only paths from the root into a real folder, and links to main. A bare or quoted name can mean anything."""
        code = (".rs", ".swift", ".kt", ".kts", ".ts", ".py", ".sh", ".toml", ".yml", ".css", ".html", ".json")
        folders = "|".join(sorted({re.escape(f.split("/")[0]) for f in self.files if "/" in f}))
        ours = rf"""(?:agentpulse/(?:blob/)?main/|(?<![\w/."'-])(?=(?:{folders})/))([\w./-]*\w\.md)\b"""
        # Names made-up paths.
        for file in sorted(f for f in self.files - {"scripts/ci-changes-test.sh"} if f.endswith(code)):
            for doc in set(re.findall(ours, read(file))):
                with self.subTest(file=file, document=doc):
                    self.assertTrue(doc in self.files, "no such document")


if __name__ == "__main__":
    unittest.main()
