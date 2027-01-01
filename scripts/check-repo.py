#!/usr/bin/env python3
"""Checks the rules that span files no compiler or test suite reads together.

Run: python3 scripts/check-repo.py
"""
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


def dependencies(manifest):
    """Names in [dependencies], without dev-dependencies."""
    section = re.search(r"^\[dependencies\]\n(.*?)(?=^\[|\Z)", manifest, re.M | re.S)
    return set(re.findall(r"^([A-Za-z0-9_-]+)(?:\.workspace)?\s*=", section[1] if section else "", re.M))


def rgb(text):
    return [h.upper()[-6:] for h in re.findall(r"0x([0-9A-Fa-f]{6,8})", text)]


class Crates(unittest.TestCase):
    def test_layers(self):
        names = {p.parent.name.removeprefix("agentpulse-") for p in ROOT.glob("crates/*/Cargo.toml")}
        self.assertEqual(names, set(CRATES), "add a new crate to CRATES")
        for name, allowed in CRATES.items():
            deps = dependencies(read(f"crates/agentpulse-{name}/Cargo.toml"))
            internal = {d.removeprefix("agentpulse-") for d in deps if d.startswith("agentpulse-")}
            with self.subTest(crate=name):
                self.assertLessEqual(internal, allowed)
                self.assertFalse(deps & BANNED)
                for dep, crates in ONLY_IN.items():
                    self.assertTrue(dep not in deps or name in crates, f"{dep} in {name}")

    def test_gpui_is_one_exact_commit(self):
        pins = re.findall(r'^gpui(?:_platform)? = \{.*?rev = "([^"]*)"', read("Cargo.toml"), re.M)
        self.assertEqual(len(pins), 2)
        self.assertEqual(len(set(pins)), 1, pins)
        self.assertRegex(pins[0], r"^[0-9a-f]{40}$")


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
        jobs = re.split(r"^  (?=[a-z-]+:\n)", read(".github/workflows/ci.yml").split("\njobs:\n")[1], flags=re.M)
        names = set()
        for job in filter(str.strip, jobs):
            named = re.search(r"^    name: (.+)$", job, re.M)
            names.add(named[1] if named else job.split(":")[0])
        wanted = set(re.findall(r'"([^"]+)"', re.search(r"REQUIRED_CHECKS = \{(.*?)\}", read("scripts/sync_homebrew.py"))[1]))
        # `changes` only decides whether the iOS jobs run.
        self.assertEqual(names - {"changes"}, wanted)

    def test_every_check_script_runs_in_ci(self):
        ci = "".join(read(p) for p in [".github/workflows/ci.yml", ".github/workflows/site.yml", "scripts/ci-ios.sh"])
        scripts = [p for g in ("scripts/check-*.py", "scripts/test_*.py", "scripts/*-test.sh", "*/check-*.py") for p in ROOT.glob(g)]
        self.assertGreater(len(scripts), 4)
        for p in scripts:
            path = str(p.relative_to(ROOT))
            self.assertTrue(path in ci, f"no workflow runs {path}")


def slug(heading):
    """GitHub's anchor for a heading."""
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading).strip().lower()
    return re.sub(r"[^\w\- ]", "", text).replace(" ", "-")


class References(unittest.TestCase):
    """A document that is moved, deleted or retitled leaves no link or comment behind."""

    @classmethod
    def setUpClass(cls):
        out = subprocess.run(["git", "ls-files", "-z"], cwd=ROOT, capture_output=True, text=True, check=True)
        cls.files = {f for f in out.stdout.split("\0") if f and (ROOT / f).is_file()}

    def test_markdown_links(self):
        for doc in sorted(f for f in self.files if f.endswith(".md")):
            text = re.sub(r"^```.*?^```", "", read(doc), flags=re.M | re.S)
            for target in re.findall(r"\]\((?!https?:|mailto:)([^)\s]+)\)", text):
                path, _, anchor = target.partition("#")
                file = ((ROOT / doc).parent / path).resolve() if path else ROOT / doc
                with self.subTest(doc=doc, link=target):
                    self.assertTrue(file.exists(), "no such file")
                    if anchor and file.suffix == ".md":
                        body = re.sub(r"^```.*?^```", "", file.read_text(encoding="utf-8"), flags=re.M | re.S)
                        self.assertIn(anchor, {slug(h) for h in re.findall(r"^#+ (.+)$", body, re.M)})

    def test_documents_named_in_code(self):
        code = (".rs", ".swift", ".kt", ".kts", ".ts", ".py", ".sh", ".toml", ".yml", ".css", ".html", ".json")
        # The first names made-up paths, the second a file it writes.
        skip = {"scripts/ci-changes-test.sh", "scripts/ci-ios.sh"}
        names = {Path(f).name for f in self.files}
        for file in sorted(f for f in self.files - skip if f.endswith(code)):
            for doc in set(re.findall(r"(?<![\w*$}<])[\w./-]*\w\.md\b", read(file))):
                with self.subTest(file=file, document=doc):
                    found = doc in names if "/" not in doc else any(f == doc or doc.endswith("/" + f) for f in self.files)
                    self.assertTrue(found, "no such document")

if __name__ == "__main__":
    unittest.main()
