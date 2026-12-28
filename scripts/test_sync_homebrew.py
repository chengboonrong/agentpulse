import base64
import hashlib
import io
import re
import unittest
from pathlib import Path
from unittest.mock import call, patch

import sync_homebrew as sync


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
        self.branch = {"commit": self.base, "protected": True,
                       "protection": {"required_status_checks": {"contexts": ["rust"]}}}
        self.refs = [{"ref": "refs/heads/homebrew/agentpulse-0.0.19", "object": {"sha": "head"}}]
        self.diff = {"ahead_by": 1, "files": [{"filename": sync.CASK, "status": "modified"}]}
        self.pr = {"number": 7, "html_url": "test", "state": "open", "draft": False,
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
        self.api.side_effect = [release(), self.branch, release(), {}, [], {"sha": "new-tree"},
                                {"sha": "head"}, {}, [], self.pr]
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
        self.api.side_effect = [release(), self.branch, release(), self.refs, self.diff,
                                [self.pr], self.pr, {"object": {"sha": "base"}}, {"merged": True}]
        sync.sync(apply=True)
        writes = [c for c in self.api.call_args_list if len(c.args) > 2]
        self.assertEqual(writes, [call(sync.APP, "pulls/7/merge", "PUT", sha="head", merge_method="squash")])

    def test_main_moved_during_run(self):
        self.api.side_effect = [self.refs, self.diff, [self.pr], self.pr, {"object": {"sha": "new-tip"}}]
        self.read_cask.return_value = ("blob", self.new)
        with self.assertRaisesRegex(ValueError, "Main changed"):
            sync.update_original(self.base, self.new, self.version)
        self.assertTrue(all(len(c.args) == 2 for c in self.api.call_args_list))

    def test_pending_checks_wait(self):
        self.api.side_effect = [self.refs, self.diff, [self.pr], dict(self.pr, mergeable_state="blocked")]
        self.read_cask.return_value = ("blob", self.new)
        sync.update_original(self.base, self.new, self.version)
        self.assertTrue(all(len(c.args) == 2 for c in self.api.call_args_list))

    def test_reject_unrelated_branch_or_changed_head(self):
        self.read_cask.return_value = ("blob", self.new)
        for diff, pr in [(dict(self.diff, ahead_by=2), self.pr),
                         (dict(self.diff, files=[]), self.pr),
                         (self.diff, dict(self.pr, state="closed")),
                         (self.diff, dict(self.pr, head=dict(self.pr["head"], sha="other")))]:
            self.api.side_effect = [self.refs, diff, [self.pr], pr]
            with self.assertRaises(ValueError):
                sync.update_original(self.base, self.new, self.version)
        self.assertTrue(all(len(c.args) == 2 for c in self.api.call_args_list))

    def test_no_writes_if_release_moves_or_protection_disabled(self):
        self.read_cask.return_value = ("blob", self.old)
        for branch in [self.branch, dict(self.branch, protected=False)]:
            self.api.side_effect = [release(), branch, release("0.0.20")]
            with self.assertRaises(ValueError):
                sync.sync(apply=True)
        self.assertTrue(all(len(c.args) == 2 for c in self.api.call_args_list))


if __name__ == "__main__":
    unittest.main()
