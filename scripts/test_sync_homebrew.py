import base64
import hashlib
import io
import re
import subprocess
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import call, patch

import sync_homebrew as sync

CHECKS = ["rust", "link", "relay", "android", "ios (iphone)", "ios (ipad)"]


def release(version="0.0.19"):
    return {
        "tag_name": f"v{version}", "draft": False, "prerelease": False,
        "assets": [
            {"name": "AgentPulse.dmg", "state": "uploaded", "digest": "sha256:" + "a" * 64},
            {"name": f"AgentPulse-{version}.dmg", "state": "uploaded",
             "digest": "sha256:" + hashlib.sha256(b"dmg").hexdigest()},
        ],
    }


class CaskTests(unittest.TestCase):
    def test_only_versioned_dmg(self):
        version, sha = sync.release_asset(release())
        self.assertEqual(version, "0.0.19")
        with patch.object(sync, "urlopen", return_value=io.BytesIO(b"dmg")) as download:
            sync.verify_download(version, sha)
            self.assertTrue(download.call_args.args[0].endswith("/v0.0.19/AgentPulse-0.0.19.dmg"))
        with patch.object(sync, "urlopen", return_value=io.BytesIO(b"other")):
            with self.assertRaisesRegex(ValueError, "does not match"):
                sync.verify_download(version, sha)

    def test_bad_releases(self):
        for change in ({"draft": True}, {"prerelease": True}, {"tag_name": "v1.0.0-rc"},
                       {"assets": release()["assets"][:1]}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                sync.release_asset({**release(), **change})
        for change in ({"state": "starter"}, {"digest": None}, {"digest": "sha256:abc"}):
            info = release()
            info["assets"][1].update(change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                sync.release_asset(info)

    def test_only_version_and_checksum_change(self):
        cask = (Path(__file__).resolve().parents[1] / sync.CASK).read_text()
        updated = sync.render(cask, "999.0.9", "a" * 64)
        self.assertEqual(sync.render(updated, "999.0.9", "a" * 64), updated)
        newer = sync.render(updated, "999.0.10", "b" * 64)
        self.assertEqual(newer, updated.replace("999.0.9", "999.0.10").replace("a" * 64, "b" * 64))
        for invalid in (newer, updated.replace("a" * 64, "c" * 64), cask + cask,
                        cask.replace("AgentPulse-#{version}.dmg", "AgentPulse.dmg")):
            with self.assertRaises(ValueError):
                sync.render(invalid, "999.0.9", "a" * 64)



class SyncTests(unittest.TestCase):
    def setUp(self):
        self.version, self.sha = sync.release_asset(release())
        template = (Path(__file__).resolve().parents[1] / sync.CASK).read_text()
        self.old = re.sub(r'^  version ".*"$', '  version "0.0.18"', template, flags=re.M)
        self.new = sync.render(self.old, self.version, self.sha)
        self.base = {"sha": "base", "commit": {"tree": {"sha": "tree"}}}
        self.head_branch = "homebrew/agentpulse-0.0.19"
        self.branch = {"commit": self.base, "protected": True,
                       "protection": {"required_status_checks": {"contexts": CHECKS}}}
        self.refs = [{"ref": "refs/heads/homebrew/agentpulse-0.0.19", "object": {"sha": "head"}}]
        self.diff = {"ahead_by": 1, "files": [{"filename": sync.CASK, "status": "modified"}]}
        self.pr = {"number": 7, "html_url": "test", "state": "open", "draft": False,
                   "user": {"login": "chengboonrong"},
                   "base": {"ref": "main", "sha": "earlier-base"}, "mergeable_state": "clean",
                   "head": {"sha": "head", "repo": {"full_name": sync.APP}}}
        for target, name, result in [(sync, "api", None), (sync, "read_cask", None),
                                     (sync, "verify_download", None),
                                     (sync.subprocess, "check_output", "chengboonrong")]:
            mock = patch.object(target, name, return_value=result)
            setattr(self, name, mock.start())
            self.addCleanup(mock.stop)

    def test_current_skips_download_and_writes(self):
        self.api.side_effect = [release(), self.branch]
        self.read_cask.return_value = ("blob", self.new)
        sync.sync(apply=True)
        self.verify_download.assert_not_called()
        self.assertTrue(all(len(c.args) == 2 for c in self.api.call_args_list))

    def test_create_both_updates(self):
        self.api.side_effect = [release(), self.branch, release(), [], {}, [], {"sha": "new-tree"},
                                {"sha": "head"}, {}, self.pr]
        self.read_cask.return_value = ("blob", self.old)
        sync.sync(apply=True)
        self.verify_download.assert_called_once_with(self.version, self.sha)
        writes = [c for c in self.api.call_args_list if len(c.args) > 2]
        self.assertEqual(writes[0].args, (sync.TAP, "contents/Casks/agentpulse.rb", "PUT"))
        self.assertEqual(writes[0].kwargs["sha"], "blob")
        self.assertEqual(base64.b64decode(writes[0].kwargs["content"]).decode(), self.new)
        self.assertEqual(writes[1].kwargs["tree"], [
            dict(path=sync.CASK, type="blob", mode="100644", content=self.new)])
        self.assertEqual(writes[-1].args, (sync.APP, "pulls", "POST"))

    def test_resume_after_tap_update_and_merge_only_verified_head(self):
        # A clean PR opened on an older base still merges against today's verified main.
        self.read_cask.side_effect = [("old", self.old), ("updated", self.new), ("head", self.new)]
        self.api.side_effect = [release(), self.branch, release(), [self.pr], self.refs, self.diff,
                                self.pr, {"object": {"sha": "base"}},
                                dict(self.branch["protection"], enforce_admins={"enabled": True}),
                                {"merged": True}]
        sync.sync(apply=True)
        writes = [c for c in self.api.call_args_list if len(c.args) > 2]
        self.assertEqual(writes, [call(sync.APP, "pulls/7/merge", "PUT", sha="head", merge_method="squash")])

    def test_main_moved_during_run(self):
        self.api.side_effect = [self.refs, self.diff, self.pr, {"object": {"sha": "new-tip"}}]
        self.read_cask.return_value = ("blob", self.new)
        with self.assertRaisesRegex(ValueError, "Main changed"):
            sync.update_original(self.base, self.new, self.version, self.head_branch, 7)
        self.assertTrue(all(len(c.args) == 2 for c in self.api.call_args_list))

    def test_pending_checks_wait(self):
        self.api.side_effect = [self.refs, self.diff, dict(self.pr, mergeable_state="blocked"),
                                {"check_runs": []}, {"state": "pending"}]
        self.read_cask.return_value = ("blob", self.new)
        sync.update_original(self.base, self.new, self.version, self.head_branch, 7)
        self.assertTrue(all(len(c.args) == 2 for c in self.api.call_args_list))

    def test_reject_unrelated_branch_or_changed_head(self):
        self.read_cask.return_value = ("blob", self.new)
        for diff, pr in [(dict(self.diff, ahead_by=2), self.pr),
                         (dict(self.diff, files=[]), self.pr),
                         (self.diff, dict(self.pr, state="closed")),
                         (self.diff, dict(self.pr, head=dict(self.pr["head"], sha="other")))]:
            self.api.side_effect = [self.refs, diff, pr]
            with self.assertRaises(ValueError):
                sync.update_original(self.base, self.new, self.version, self.head_branch, 7)
        self.assertTrue(all(len(c.args) == 2 for c in self.api.call_args_list))

    def test_no_writes_if_release_moves_or_protection_disabled(self):
        self.read_cask.return_value = ("blob", self.old)
        empty = dict(self.branch, protection={"required_status_checks": {"contexts": []}})
        for branch, error in [(self.branch, "Release changed"),
                              (dict(self.branch, protected=False), "no longer protected"),
                              (empty, "no required checks")]:
            self.api.side_effect = [release(), branch, release("0.0.20")]
            with self.assertRaisesRegex(ValueError, error):
                sync.sync(apply=True)
        self.assertTrue(all(len(c.args) == 2 for c in self.api.call_args_list))


def gh_error():
    return subprocess.CalledProcessError(1, "gh")


class FakeGitHub:
    """Just enough GitHub for sync_homebrew: commits, refs, PRs and both casks."""

    def __init__(self, cask, info):
        self.release, self.tap = info, cask
        self.trees = {"t0": {sync.CASK: cask, "README.md": "readme"}}
        self.commits = {"c0": ("t0", None)}
        self.refs = {"main": "c0"}
        self.pulls, self.writes = [], []
        self.checks, self.enforce_admins = "blocked", True
        self.required = CHECKS.copy()
        self.runs = [{"name": "rust", "conclusion": None}]
        self.status = "pending"
        self.before_write = None  # (n, hook): call hook once, before the nth write

    def chain(self, sha):
        while sha:
            yield sha
            sha = self.commits[sha][1]

    def files(self, sha):
        return self.trees[self.commits[sha][0]]

    def commit(self, parent, files):
        tree = f"t{len(self.trees)}"
        self.trees[tree] = files
        sha = f"c{len(self.commits)}"
        self.commits[sha] = (tree, parent)
        return tree, sha

    def view(self, pr):
        return dict(number=pr["number"], html_url=f"pr{pr['number']}", state=pr["state"],
                    draft=pr["draft"], mergeable_state=self.checks if pr["state"] == "open" else None,
                    user={"login": pr["author"]}, base={"ref": pr["base"]},
                    head={"sha": self.refs.get(pr["branch"]), "repo": {"full_name": pr["repo"]}})

    def api(self, repo, path, method="GET", **body):
        if method != "GET":
            if self.before_write and self.before_write[0] == len(self.writes):
                hook, self.before_write = self.before_write[1], None
                hook()
            self.writes.append((repo, path, method, body))
        path, _, query = path.partition("?")
        if repo == sync.TAP:
            blob = hashlib.sha256(self.tap.encode()).hexdigest()
            if method == "PUT":
                if body["sha"] != blob:
                    raise gh_error()  # 409: the cask changed since it was read
                self.tap = base64.b64decode(body["content"]).decode()
                return {}
            return {"sha": blob, "content": base64.b64encode(self.tap.encode()).decode()}
        if path == "releases/latest":
            return self.release
        if path == "branches/main":
            main = self.refs["main"]
            return {"protected": True,
                    "protection": {"required_status_checks": {"contexts": CHECKS}},
                    "commit": {"sha": main, "commit": {"tree": {"sha": self.commits[main][0]}}}}
        if path == "branches/main/protection":
            return {"enforce_admins": {"enabled": self.enforce_admins},
                    "required_status_checks": {"contexts": self.required}}
        if path.startswith("commits/"):
            _, sha, resource = path.split("/")
            assert sha == self.refs[self.pulls[0]["branch"]]
            if resource == "check-runs":
                return {"check_runs": self.runs}
            if resource == "status":
                return {"state": self.status}
        if path == f"contents/{sync.CASK}":
            ref = query.removeprefix("ref=")
            text = self.files(self.refs.get(ref, ref))[sync.CASK]
            return {"sha": "blob", "content": base64.b64encode(text.encode()).decode()}
        if path.startswith("git/matching-refs/heads/"):
            prefix = path.removeprefix("git/matching-refs/heads/")
            return [{"ref": f"refs/heads/{name}", "object": {"sha": sha}}
                    for name, sha in self.refs.items() if name.startswith(prefix)]
        if path == "git/ref/heads/main":
            return {"object": {"sha": self.refs["main"]}}
        if path == "git/trees":
            files = dict(self.trees[body["base_tree"]])
            files.update({entry["path"]: entry["content"] for entry in body["tree"]})
            tree = f"t{len(self.trees)}"
            self.trees[tree] = files
            return {"sha": tree}
        if path == "git/commits":
            sha = f"c{len(self.commits)}"
            self.commits[sha] = (body["tree"], body["parents"][0])
            return {"sha": sha}
        if path == "git/refs":
            name = body["ref"].removeprefix("refs/heads/")
            if name in self.refs:
                raise gh_error()  # 422: reference already exists
            self.refs[name] = body["sha"]
            return {}
        if path.startswith("compare/"):
            base, head = path.removeprefix("compare/").split("...")
            ancestors = set(self.chain(base))
            ahead = [sha for sha in self.chain(head) if sha not in ancestors]
            merge_base = next(sha for sha in self.chain(head) if sha in ancestors)
            old, new = self.files(merge_base), self.files(head)
            return {"ahead_by": len(ahead), "files": [
                {"filename": name, "status": "modified" if name in old else "added"}
                for name in sorted(new) if old.get(name) != new[name]]}
        if path == "pulls" and method == "POST":
            if any(pr["branch"] == body["head"] and pr["state"] == "open" for pr in self.pulls):
                raise gh_error()  # 422: a pull request already exists
            self.pulls.insert(0, {"number": len(self.pulls) + 1, "branch": body["head"],
                                  "state": "open", "author": "chengboonrong", "draft": False,
                                  "base": body["base"], "repo": sync.APP})
            return {"html_url": "new"}
        if path == "pulls":
            branch = query.split("head=chengboonrong:")[1]
            return [self.view(pr) for pr in self.pulls if pr["branch"] == branch
                    and ("base=main" not in query or pr["base"] == "main")
                    and ("state=all" in query or pr["state"] == "open")]
        number = int(path.split("/")[1])
        pr = next(pr for pr in self.pulls if pr["number"] == number)
        if method == "GET":
            return self.view(pr)
        # PUT merge, as branch protection with enforce_admins applies it to an admin.
        head = self.refs[pr["branch"]]
        if (pr["state"] != "open" or body["sha"] != head or self.checks != "clean"
                or set(body) != {"sha", "merge_method"}):
            raise gh_error()
        merge_base = next(sha for sha in self.chain(head) if sha in set(self.chain(self.refs["main"])))
        files = dict(self.files(self.refs["main"]))
        files.update({k: v for k, v in self.files(head).items() if self.files(merge_base).get(k) != v})
        self.refs["main"] = self.commit(self.refs["main"], files)[1]
        pr["state"] = "closed"
        return {"merged": True}


class FakeGitHubTests(unittest.TestCase):
    """End-to-end runs against a fake GitHub, including failures and concurrent runs."""

    def setUp(self):
        template = (Path(__file__).resolve().parents[1] / sync.CASK).read_text()
        self.old = re.sub(r'^  version ".*"$', '  version "0.0.18"', template, flags=re.M)
        self.version, self.sha = sync.release_asset(release())
        self.new = sync.render(self.old, self.version, self.sha)
        self.gh = FakeGitHub(self.old, release())
        self.login = "chengboonrong"
        for target, name, value in [(sync, "api", self.gh.api),
                                    (sync, "verify_download", lambda *args: None),
                                    (sync.subprocess, "check_output", lambda *a, **k: self.login)]:
            mock = patch.object(target, name, side_effect=value)
            mock.start()
            self.addCleanup(mock.stop)

    def run_quietly(self):
        with redirect_stdout(io.StringIO()) as out:
            sync.sync(apply=True)
        return out.getvalue()

    def main_cask(self):
        return self.gh.files(self.gh.refs["main"])[sync.CASK]

    def assert_finishes(self, prs=("closed",)):
        """Later runs, with checks passing, leave both casks current and one merged PR."""
        self.gh.checks = "clean"
        for _ in range(3):
            if "Both casks are current" in self.run_quietly():
                break
        self.assertEqual((self.gh.tap, self.main_cask()), (self.new, self.new))
        self.assertEqual([pr["state"] for pr in self.gh.pulls], list(prs))
        self.assertEqual(self.gh.files(self.gh.refs["main"])["README.md"], "readme")
        writes = len(self.gh.writes)
        self.assertIn("Both casks are current", self.run_quietly())
        self.assertEqual(len(self.gh.writes), writes)

    def test_waits_for_checks_then_merges_only_the_cask(self):
        self.run_quietly()
        self.assertEqual((self.gh.tap, self.main_cask()), (self.new, self.old))
        for state in ("blocked", "unstable", "behind", "unknown", None):
            self.gh.checks = state
            self.assertIn("Waiting", self.run_quietly())
            self.assertEqual(self.main_cask(), self.old, state)
        self.assert_finishes()
        merges = [w for w in self.gh.writes if w[1].endswith("/merge")]
        self.assertEqual(merges, [(sync.APP, "pulls/1/merge", "PUT",
                                   {"sha": self.gh.refs["homebrew/agentpulse-0.0.19"],
                                    "merge_method": "squash"})])

    def test_failed_checks_report_errors(self):
        self.run_quietly()
        writes = len(self.gh.writes)
        for state in ("blocked", "unstable"):
            self.gh.checks = state
            for result in ("failure", "cancelled", "timed_out"):
                with self.subTest(state=state, result=result):
                    self.gh.runs = [{"name": "link", "conclusion": None},
                                    {"name": "rust", "conclusion": result}]
                    with self.assertRaisesRegex(ValueError, "rust.*" + result):
                        self.run_quietly()
        self.gh.runs = [{"name": "rust", "conclusion": "skipped"}]
        self.gh.status = "failure"
        with self.assertRaisesRegex(ValueError, "status.*failed"):
            self.run_quietly()
        self.assertEqual(len(self.gh.writes), writes)

    def test_merge_conflict_reports_error(self):
        self.run_quietly()
        writes = len(self.gh.writes)
        self.gh.checks = "dirty"
        with self.assertRaisesRegex(ValueError, "conflict"):
            self.run_quietly()
        self.assertEqual(len(self.gh.writes), writes)
        self.assert_finishes()

    def test_closed_pr_with_deleted_branch_writes_nothing(self):
        self.run_quietly()
        pr = self.gh.pulls[0]
        pr["state"] = "closed"
        del self.gh.refs[pr["branch"]]
        self.gh.tap = self.old
        self.gh.writes.clear()
        with self.assertRaisesRegex(ValueError, "closed"):
            self.run_quietly()
        self.assertEqual(self.gh.writes, [])

    def test_rechecks_required_checks_at_merge_time(self):
        self.run_quietly()
        self.gh.checks = "clean"
        self.gh.writes.clear()
        for check in CHECKS:
            with self.subTest(missing=check):
                self.gh.required = [name for name in CHECKS if name != check] + ["extra"]
                with self.assertRaisesRegex(ValueError, re.escape(check)):
                    self.run_quietly()
        self.gh.required = []
        with self.assertRaisesRegex(ValueError, "rust"):
            self.run_quietly()
        self.assertEqual(self.gh.writes, [])
        self.gh.required = CHECKS + ["extra"]
        self.assert_finishes()

    def test_resumes_after_failure_at_each_write(self):
        for step in range(5):  # tap, tree, commit, ref, pull request
            with self.subTest(step=step):
                self.setUp()
                self.run_quietly()
                failing = self.gh.writes[step]
                self.setUp()
                calls = iter(range(10))
                api = self.gh.api

                def flaky(repo, path, method="GET", **body):
                    if method != "GET" and next(calls) == step:
                        raise gh_error()
                    return api(repo, path, method, **body)

                with patch.object(sync, "api", side_effect=flaky), self.assertRaises(
                        subprocess.CalledProcessError):
                    self.run_quietly()
                self.assertNotIn(failing, self.gh.writes)
                self.assert_finishes()

    def test_merge_refused_or_lost_reply(self):
        self.run_quietly()
        self.gh.checks = "clean"
        self.gh.before_write = (len(self.gh.writes), lambda: setattr(self.gh, "checks", "blocked"))
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_quietly()
        self.assertEqual(self.main_cask(), self.old)
        api = self.gh.api

        def reply_lost(repo, path, method="GET", **body):
            result = api(repo, path, method, **body)
            if path.endswith("/merge"):
                raise gh_error()
            return result

        self.gh.checks = "clean"
        with patch.object(sync, "api", side_effect=reply_lost), self.assertRaises(
                subprocess.CalledProcessError):
            self.run_quietly()
        self.assert_finishes()

    def test_concurrent_run_before_each_write(self):
        # Another run finishes just before this run's nth write: GitHub rejects the stale write.
        for step in range(6):  # tap, tree, commit, ref, pull request, merge
            with self.subTest(step=step):
                self.setUp()
                if step == 5:
                    self.run_quietly()
                    self.gh.checks = "clean"
                self.gh.before_write = (len(self.gh.writes) if step == 5 else step,
                                        self.run_quietly)
                with self.assertRaises((subprocess.CalledProcessError, ValueError)):
                    self.run_quietly()
                self.assertEqual(len(self.gh.pulls), 1)
                self.assert_finishes()

    def test_one_cask_already_updated(self):
        self.gh.tap = self.new
        self.assert_finishes()
        self.assertFalse([w for w in self.gh.writes if w[0] == sync.TAP])
        self.setUp()
        self.gh.trees["t0"][sync.CASK] = self.new
        self.assert_finishes(prs=())
        self.assertEqual([w[0] for w in self.gh.writes], [sync.TAP])

    def test_tampered_branch_or_pr_never_merges(self):
        branch = "homebrew/agentpulse-0.0.19"
        tamper = {
            "extra file": lambda: self.gh.refs.update({branch: self.gh.commit(
                self.gh.refs[branch], dict(self.gh.files(self.gh.refs[branch]), x="x"))[1]}),
            "force-pushed cask": lambda: self.gh.refs.update({branch: self.gh.commit(
                "c0", dict(self.gh.files("c0"), **{sync.CASK: self.new + "# extra\n"}))[1]}),
            "closed PR": lambda: self.gh.pulls[0].update(state="closed"),
            "other author": lambda: self.gh.pulls[0].update(author="someone-else"),
            "fork": lambda: self.gh.pulls[0].update(repo="someone-else/agentpulse"),
            "draft": lambda: self.gh.pulls[0].update(draft=True),
            "other base": lambda: self.gh.pulls[0].update(base="other"),
            "admins exempt": lambda: setattr(self.gh, "enforce_admins", False),
        }
        for name, change in tamper.items():
            with self.subTest(name):
                self.setUp()
                self.run_quietly()
                change()
                self.gh.checks = "clean"
                with self.assertRaises(ValueError):
                    self.run_quietly()
                self.assertEqual(self.main_cask(), self.old)
                self.assertFalse([w for w in self.gh.writes if w[1].endswith("/merge")])

    def test_head_moves_between_verification_and_merge(self):
        self.run_quietly()
        self.gh.checks = "clean"
        branch = "homebrew/agentpulse-0.0.19"
        self.gh.before_write = (len(self.gh.writes), lambda: self.gh.refs.update({
            branch: self.gh.commit(self.gh.refs[branch],
                                   dict(self.gh.files(self.gh.refs[branch]), x="x"))[1]}))
        with self.assertRaises(subprocess.CalledProcessError):
            self.run_quietly()
        self.assertEqual(self.main_cask(), self.old)

    def test_bad_release_or_login_writes_nothing(self):
        cases = {
            "downgrade": lambda: setattr(self.gh, "release", release("0.0.17")),
            "changed digest": lambda: (setattr(self.gh, "tap", self.new),
                                       self.gh.release["assets"][1].update(digest="sha256:" + "f" * 64)),
            "missing asset": lambda: self.gh.release["assets"].pop(1),
            "prerelease": lambda: self.gh.release.update(prerelease=True),
            "draft": lambda: self.gh.release.update(draft=True),
            "other account": lambda: setattr(self, "login", "someone-else"),
        }
        for name, change in cases.items():
            with self.subTest(name):
                self.setUp()
                change()
                with self.assertRaises(ValueError):
                    self.run_quietly()
                self.assertEqual(self.gh.writes, [])
        self.setUp()
        with patch.object(sync, "api", side_effect=gh_error()), self.assertRaises(
                subprocess.CalledProcessError):
            self.run_quietly()  # an expired gh login fails on the first read


if __name__ == "__main__":
    unittest.main()
