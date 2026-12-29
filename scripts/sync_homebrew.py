"""Sync the two AgentPulse casks from the latest stable GitHub release."""
import argparse
import base64
import hashlib
import json
import re
import subprocess
from urllib.request import urlopen

APP = "chengboonrong/agentpulse"
TAP = "chengboonrong/homebrew-tap"
CASK = "Casks/agentpulse.rb"
VERSION = r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)"
DMG_URL = f"https://github.com/{APP}/releases/download/v{{version}}/AgentPulse-{{version}}.dmg"


def api(repo, path, method="GET", **body):
    args = ["gh", "api", "--hostname", "github.com", f"repos/{repo}/{path}", "--method", method]
    if body:
        args += ["--input", "-"]
    return json.loads(subprocess.check_output(args, input=json.dumps(body).encode(), timeout=90))


def release_asset(release):
    tag = release["tag_name"]
    if release["draft"] or release["prerelease"] or not re.fullmatch("v" + VERSION, tag):
        raise ValueError(f"Expected a stable vX.Y.Z release, got {tag!r}")
    version = tag[1:]
    name = f"AgentPulse-{version}.dmg"
    matches = [asset for asset in release["assets"] if asset["name"] == name]
    if len(matches) != 1 or matches[0]["state"] != "uploaded":
        raise ValueError(f"Expected one uploaded {name}")
    digest = matches[0].get("digest") or ""
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
        raise ValueError(f"Missing or invalid GitHub SHA-256 for {name}")
    return version, digest[7:]


def verify_download(version, sha):
    digest = hashlib.sha256()
    with urlopen(DMG_URL.format(version=version), timeout=60) as response:
        for chunk in iter(lambda: response.read(1024 * 1024), b""):
            digest.update(chunk)
    if digest.hexdigest() != sha:
        raise ValueError("The downloaded DMG does not match GitHub's SHA-256")


def render(text, version, sha):
    pattern = rf'^  version "({VERSION})"\n  sha256 "([0-9a-f]{{64}})"$'
    matches = re.findall(pattern, text, re.M)
    url = DMG_URL.format(version="#{version}")
    if len(matches) != 1 or f'  url "{url}"' not in text.splitlines():
        raise ValueError("Unexpected AgentPulse cask format or download URL")
    old, checksum = matches[0]
    if tuple(map(int, old.split("."))) > tuple(map(int, version.split("."))):
        raise ValueError(f"Refusing downgrade from {old} to {version}")
    if old == version and checksum != sha:
        raise ValueError(f"Checksum changed for existing version {old}")
    return re.sub(pattern, f'  version "{version}"\n  sha256 "{sha}"', text, flags=re.M)


def read_cask(repo, ref="main"):
    file = api(repo, f"contents/{CASK}?ref={ref}")
    return file["sha"], base64.b64decode(file["content"]).decode()


def update_original(base, text, version):
    """Create an immutable one-commit branch, or resume it after an interrupted run."""
    branch = f"homebrew/agentpulse-{version}"
    title = f"Update AgentPulse Homebrew cask to {version}"
    ref = f"refs/heads/{branch}"
    refs = api(APP, f"git/matching-refs/heads/{branch}")
    head = next((r["object"]["sha"] for r in refs if r["ref"] == ref), None)
    if not head:
        tree = api(APP, "git/trees", "POST", base_tree=base["commit"]["tree"]["sha"],
                   tree=[dict(path=CASK, mode="100644", type="blob", content=text)])
        head = api(APP, "git/commits", "POST", message=title, parents=[base["sha"]],
                   tree=tree["sha"])["sha"]
        api(APP, "git/refs", "POST", ref=ref, sha=head)
    else:
        # A branch name alone must never authorize merging someone else's changes.
        diff = api(APP, f"compare/{base['sha']}...{head}")
        files = [(f["filename"], f["status"]) for f in diff["files"]]
        if (diff["ahead_by"] != 1 or files != [(CASK, "modified")]
                or read_cask(APP, head)[1] != text):
            raise ValueError(f"Unexpected changes on {branch}, inspect it manually")

    prs = api(APP, f"pulls?state=all&base=main&head=chengboonrong:{branch}")
    if not prs:
        pr = api(APP, "pulls", "POST", title=title, head=branch, base="main",
                 body=f"Verified the SHA-256 of [the versioned DMG]({DMG_URL.format(version=version)}).")
        print("Opened", pr["html_url"])
        return
    pr = api(APP, f"pulls/{prs[0]['number']}")
    if (pr["state"] != "open" or pr["draft"] or pr["base"]["ref"] != "main"
            or pr["head"]["repo"]["full_name"] != APP or pr["head"]["sha"] != head):
        raise ValueError(f"PR changed or closed, inspect {pr['html_url']}")
    # Recheck on each tick. Never enable a future merge of an unverified head.
    if pr["mergeable_state"] != "clean":
        print("Waiting for checks on", pr["html_url"])
        return
    # PR base.sha can reflect the day the PR was opened, even when it is clean.
    if api(APP, "git/ref/heads/main")["object"]["sha"] != base["sha"]:
        raise ValueError("Main changed during verification, retry later")
    # Without this, GitHub lets an admin account merge past failing required checks.
    if not api(APP, "branches/main/protection/enforce_admins")["enabled"]:
        raise ValueError("Branch protection no longer applies to admins, merge manually")
    result = api(APP, f"pulls/{pr['number']}/merge", "PUT", sha=head, merge_method="squash")
    if not result["merged"]:
        raise ValueError(result["message"])
    print("Merged", pr["html_url"])


def sync(apply=False):
    version, sha = release_asset(api(APP, "releases/latest"))
    base = api(APP, "branches/main")
    _, original = read_cask(APP, base["commit"]["sha"])
    blob, tap = read_cask(TAP)
    new_original = render(original, version, sha)
    new_tap = render(tap, version, sha)
    if original == new_original and tap == new_tap:
        print(f"Both casks are current at {version}")
        return

    verify_download(version, sha)
    print(f"Verified AgentPulse {version} ({sha})")
    if not apply:
        print("Dry run. No changes made.")
        return
    if subprocess.check_output(["gh", "api", "--hostname", "github.com", "user", "--jq", ".login"],
                               text=True, timeout=30).strip() != "chengboonrong":
        raise ValueError("Unexpected GitHub account")
    if not base["protected"] or not base["protection"]["required_status_checks"]["contexts"]:
        raise ValueError("AgentPulse main is no longer protected")
    if release_asset(api(APP, "releases/latest")) != (version, sha):
        raise ValueError("Release changed during verification, retry later")
    if tap != new_tap:
        api(TAP, f"contents/{CASK}", "PUT", branch="main", sha=blob,
            message=f"Update AgentPulse to {version}",
            content=base64.b64encode(new_tap.encode()).decode())
        print("Updated", TAP)
    if original != new_original:
        update_original(base["commit"], new_original, version)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true", help="write to GitHub (default is dry run)")
    sync(parser.parse_args().apply)
