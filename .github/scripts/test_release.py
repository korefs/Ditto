"""Offline guardrail tests. No credentials, GitHub calls or real releases."""
from hashlib import sha256
from pathlib import Path
import json
import os
import plistlib
import shutil
import tempfile
import unittest
from unittest.mock import patch

import package
import release


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.version = json.loads(Path(".release-please-manifest.json").read_text())["."]
        self.env = dict(CHANNEL="stable", GITHUB_REF="refs/heads/main", GITHUB_EVENT_NAME="workflow_dispatch",
                        VERSION=self.version, GITHUB_RUN_NUMBER="14", GITHUB_RUN_ATTEMPT="1", GITHUB_SHA="c" * 40)
        self.tag = f"v{self.version}"

    def test_release_requires_manual_stable_on_main_and_exact_version(self):
        self.assertEqual(release.release_tag(self.env), self.tag)
        for invalid in [dict(GITHUB_EVENT_NAME="schedule"), dict(GITHUB_EVENT_NAME="push"),
                        dict(GITHUB_EVENT_NAME="pull_request"),
                        dict(GITHUB_REF="refs/heads/preview"), dict(VERSION=""), dict(VERSION="999.999.999"),
                        dict(CHANNEL="unknown")]:
            with self.subTest(**invalid), self.assertRaises(SystemExit):
                release.release_tag(self.env | invalid)

    def test_stable_requires_a_pinned_draft(self):
        for result in [[], [dict(draft=False, tag_name=self.tag)],
                       [dict(draft=True, prerelease=False, tag_name=self.tag, target_commitish="main")]]:
            with patch.object(release, "api", return_value=result), self.assertRaises(SystemExit):
                release.resolve(self.env, self.tag)

    def merge_event(self, action="closed", merged=True, base="main", repo="korefs/Ditto",
                    branch="release-please--branches--main--components--ditto", sha="a" * 40):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        path = Path(folder.name, "event.json")
        pr = dict(merged=merged, base=dict(ref=base), head=dict(ref=branch, repo=dict(full_name=repo)),
                  merge_commit_sha=sha)
        path.write_text(json.dumps(dict(action=action, pull_request=pr)), encoding="utf-8")
        return self.env | dict(CHANNEL="nightly", GITHUB_EVENT_NAME="pull_request",
                               GITHUB_REPOSITORY="korefs/Ditto", GITHUB_EVENT_PATH=str(path))

    def test_only_release_merges_and_manual_runs_can_build_nightlies(self):
        for trigger in ["schedule", "push"]:
            with self.assertRaises(SystemExit):
                release.release_tag(self.env | dict(CHANNEL="nightly", GITHUB_EVENT_NAME=trigger))
        for invalid in [dict(action="opened"), dict(merged=False), dict(base="other"), dict(repo="fork/Ditto"),
                        dict(branch="feat/other"), dict(sha=None)]:
            with self.subTest(**invalid), patch.object(release, "api"), self.assertRaises(SystemExit):
                release.plan(self.merge_event(**invalid), "nightly-14.1")
        manual = self.env | dict(CHANNEL="nightly")
        with patch.object(release, "api") as api:
            release.plan(manual, "nightly-14.1")
            api.assert_not_called()
        self.assertEqual(release.nightly_source(manual), manual["GITHUB_SHA"])

    def test_nightly_pins_the_merge_and_skips_an_already_published_commit(self):
        env = self.merge_event()
        self.assertEqual(release.release_tag(env), "nightly-14.1")
        old = dict(prerelease=True, draft=False, tag_name="nightly-13.1", target_commitish="a" * 40)
        with patch.object(release, "api", return_value=[]), patch.object(release, "output") as output:
            release.plan(env, "nightly-14.1")
            release.resolve(env, "nightly-14.1")
            output.assert_called_once_with(sha="a" * 40, tag="nightly-14.1", channel="nightly")
        with patch.object(release, "api", return_value=[old]), patch.object(release, "output") as output:
            release.plan(env, "nightly-14.1")
            output.assert_called_once_with(skip="true")

    def test_nightly_retry_can_only_use_a_plan_from_this_workflow_run(self):
        env = self.env | dict(CHANNEL="nightly", GITHUB_RUN_ATTEMPT="2")
        self.assertEqual(release.release_tag(env), "nightly-14.2")
        self.assertEqual(release.release_tag(env | dict(TAG="nightly-14.1")), "nightly-14.1")
        for wrong in ["nightly-15.1", "nightly-14.3", "nightly-14.0", self.tag]:
            with self.assertRaises(SystemExit):
                release.release_tag(env | dict(TAG=wrong))

    def test_debian_versions_distinguish_nightly_runs_and_retries(self):
        self.assertEqual(package.deb_version(self.version, "stable", self.tag), self.version)
        for build in ["14.1", "14.2", "15.1"]:
            self.assertEqual(package.deb_version(self.version, "nightly", f"nightly-{build}"),
                             f"{self.version}~nightly.{build}")

    def test_installed_channel_identities_do_not_collide(self):
        with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, GITHUB_RUN_NUMBER="14"):
            root = Path(folder)
            for item in ["LICENSES.md", "assets/NotoSansSC-OFL.txt", "assets/icon.png"]:
                (root / item).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(item, root / item)
            binary = root / "Ditto"
            binary.write_bytes(b"test")
            original = Path.cwd()
            try:
                os.chdir(root)
                for nightly in [False, True]:
                    suffix = "-nightly" if nightly else ""
                    name = "Ditto Nightly" if nightly else "Ditto"
                    with patch.object(package, "run") as run, patch.object(
                        package.subprocess, "check_output", return_value="shlibs:Depends=libc6"
                    ):
                        def inspect(*cmd):
                            if cmd[0] == "dpkg-deb":
                                stage = cmd[-2]
                                self.assertIn(f"Package: ditto{suffix}\n", (stage / "DEBIAN/control").read_text())
                                self.assertTrue((stage / f"usr/bin/ditto{suffix}").exists())
                                desktop = (stage / f"usr/share/applications/ditto-ditado{suffix}.desktop").read_text()
                                self.assertIn(f"Name={name}\n", desktop)
                                self.assertIn(f"Exec=/usr/bin/ditto{suffix}\n", desktop)
                        run.side_effect = inspect
                        package.linux_deb(binary, root / "out.deb", self.version, nightly)
                        self.assertTrue(any(call.args[0] == "dpkg-deb" for call in run.call_args_list))
                        package.mac_bundle(binary, root / "out.zip", self.version, nightly)
                        info = plistlib.loads(Path("target/Ditto.app/Contents/Info.plist").read_bytes())
                        self.assertEqual(info["CFBundleDisplayName"], name)
                        self.assertEqual(info["CFBundleIdentifier"], "com.korefs.ditto" + (".nightly" if nightly else ""))
            finally:
                os.chdir(original)

    def test_publish_only_verified_sets_and_never_mark_nightly_latest(self):
        for channel in ["stable", "nightly"]:
            for failure in [None, "missing", "missing-deb", "corrupt", "unfinished", "changed"]:
                with self.subTest(channel=channel, failure=failure):
                    self.simulate(channel, failure)

    def test_merged_release_can_only_publish_a_prerelease_of_its_own_commit(self):
        self.simulate("nightly", None, self.merge_event(), "a" * 40)
        self.simulate("nightly", "wrong-commit", self.merge_event(), self.env["GITHUB_SHA"])

    def simulate(self, channel, failure, event=None, source=None):
        nightly = channel == "nightly"
        sha = source or self.env["GITHUB_SHA"]
        tag = "nightly-14.1" if nightly else self.tag
        env = (event or self.env) | dict(CHANNEL=channel, TAG=tag, SOURCE_SHA=sha, DRAFT_ID="21")
        draft = dict(id=21, draft=True, target_commitish=sha, tag_name=tag, prerelease=nightly)
        calls = []

        def api(path, method="GET", **data):
            if method == "PATCH":
                calls.append(data)
            if method == "POST":
                self.assertTrue(nightly and data["draft"] and data["prerelease"])
                self.assertEqual(data["target_commitish"], sha)
            if path.startswith("?"):
                return [] if nightly else [draft]
            return draft

        def upload(args, **kwargs):
            self.assertEqual(args[:4], ["gh", "release", "upload", tag])
            deb = Path("dist/Ditto-linux-x86_64.deb")
            self.assertIn(str(deb), args)
            self.assertIn(f"{sha256(deb.read_bytes()).hexdigest()}  {deb.name}", Path("dist/SHA256SUMS").read_text())
            draft["assets"] = [dict(name=f.name, state="uploaded", digest="sha256:" + sha256(f.read_bytes()).hexdigest())
                               for f in Path("dist").iterdir()]
            if failure == "corrupt":
                draft["assets"][0]["digest"] = None
            if failure == "unfinished":
                draft["assets"].append(dict(name="stale", state="starter"))
            if failure == "changed":
                draft["target_commitish"] = "f" * 40

        with tempfile.TemporaryDirectory() as directory:
            original = Path.cwd()
            try:
                os.chdir(directory)
                Path("dist").mkdir()
                for name in release.FILES:
                    if failure == "missing-deb" and name.endswith(".deb"):
                        continue
                    if failure == "missing" and "aarch64" in name:
                        continue
                    Path("dist", name).write_bytes(name.encode())
                with patch.object(release, "api", api), patch.object(release.subprocess, "run", upload):
                    if failure:
                        with self.assertRaises(SystemExit):
                            release.publish(env, tag)
                        self.assertEqual(calls, [])
                    else:
                        release.publish(env, tag)
                        self.assertEqual(calls, [dict(draft=False, prerelease=nightly, make_latest=str(not nightly).lower())])
            finally:
                os.chdir(original)


if __name__ == "__main__":
    unittest.main()
