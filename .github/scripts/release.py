"""Select and verify GitHub releases. Only the publish job makes them public."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

FILES = {
    "Ditto-windows-x86_64.exe",
    "Ditto-linux-x86_64",
    "Ditto-linux-x86_64.deb",
    "Ditto-linux-x86_64.tar.gz",
    "Ditto-macos-aarch64.zip",
    "Ditto-macos-x86_64.zip",
}


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def api(path, method="GET", **data):
    cmd = ["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/releases{path}", "--method", method]
    if data:
        cmd += ["--input", "-"]
    return json.loads(subprocess.check_output(cmd, input=json.dumps(data).encode() if data else None))


def output(**values):
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        for key, value in values.items():
            print(f"{key}={value}", file=out)


def nightly_source(env):
    if env["GITHUB_EVENT_NAME"] == "workflow_dispatch":
        return env["GITHUB_SHA"]
    require(env["GITHUB_EVENT_NAME"] == "pull_request", "Unexpected nightly trigger.")
    event = json.loads(Path(env["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
    pr = event["pull_request"]
    require(event["action"] == "closed" and pr["merged"] and pr["base"]["ref"] == "main"
            and pr["head"]["repo"]["full_name"] == env["GITHUB_REPOSITORY"]
            and pr["head"]["ref"] == "release-please--branches--main--components--ditto",
            "Automatic nightlies require a merged Ditto release PR.")
    sha = pr["merge_commit_sha"]
    require(re.fullmatch(r"[0-9a-f]{40}", sha or ""), "Missing merge commit.")
    return sha


def release_tag(env):
    require(env["GITHUB_REF"] == "refs/heads/main", "Releases must run on main.")
    event = env["GITHUB_EVENT_NAME"]
    channel = env["CHANNEL"]
    if channel == "nightly":
        require(event in ("pull_request", "workflow_dispatch"), "Unexpected nightly trigger.")
        run = int(env["GITHUB_RUN_NUMBER"])
        attempt = int(env["GITHUB_RUN_ATTEMPT"])
        # "Re-run failed jobs" keeps outputs from an earlier successful plan.
        tag = env.get("TAG", f"nightly-{run}.{attempt}")
        match = re.fullmatch(rf"nightly-{run}\.([1-9][0-9]*)", tag)
        require(match and int(match[1]) <= attempt, "Invalid nightly build number.")
        return tag
    require(channel == "stable" and event == "workflow_dispatch", "Stable requires manual dispatch.")
    version = env.get("VERSION", "")
    require(re.fullmatch(r"\d+\.\d+\.\d+", version), "Enter a stable version such as 0.10.0.")
    manifest = json.loads(Path(".release-please-manifest.json").read_text())["."]
    package = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
    require(version == manifest == package, "Merge the matching Release Please PR before publishing.")
    return f"v{version}"


def find_draft(tag, nightly=False):
    matches = [r for r in api("?per_page=100") if r["tag_name"] == tag]
    if not matches:
        return None
    require(len(matches) == 1, "Ambiguous release tag.")
    release = matches[0]
    require(release["draft"] and release["prerelease"] == nightly, "Version published or wrong channel.")
    require(re.fullmatch(r"[0-9a-f]{40}", release["target_commitish"]), "Expected a pinned release commit.")
    return release


def plan(env, tag):
    if env["CHANNEL"] == "stable":
        # Reuse the draft after a failed build instead of trying to recreate its tag.
        output(create="true" if not find_draft(tag) else "false")
    elif env["GITHUB_EVENT_NAME"] == "pull_request":
        sha = nightly_source(env)
        done = any(r["prerelease"] and not r["draft"] and r["tag_name"].startswith("nightly-")
                   and r["target_commitish"] == sha for r in api("?per_page=100"))
        if done:
            print("This commit already has a nightly.")
            output(skip="true")


def resolve(env, tag):
    if env["CHANNEL"] == "nightly":
        output(sha=nightly_source(env), tag=tag, channel="nightly")
    else:
        release = find_draft(tag)
        require(release, "No draft for this version. Merge the Release Please PR first.")
        output(sha=release["target_commitish"], tag=tag, channel="stable", draft=release["id"])


def checksums(folder):
    require({p.name for p in folder.iterdir()} == FILES, "Incomplete or unexpected release artifacts.")
    digests = {}
    for name in sorted(FILES):
        path = folder / name
        require(path.is_file() and not path.is_symlink() and path.stat().st_size, f"Invalid asset {name}")
        with path.open("rb") as src:
            digests[name] = hashlib.file_digest(src, "sha256").hexdigest()
    sums = folder / "SHA256SUMS"
    sums.write_text("".join(f"{digest}  {name}\n" for name, digest in digests.items()), encoding="ascii")
    digests[sums.name] = hashlib.sha256(sums.read_bytes()).hexdigest()
    return digests


def publish(env, tag):
    sha = env["SOURCE_SHA"]
    require(env["TAG"] == tag and re.fullmatch(r"[0-9a-f]{40}", sha), "Incorrect tag or source.")
    folder = Path("dist")
    digests = checksums(folder)
    nightly = env["CHANNEL"] == "nightly"
    if nightly:
        require(sha == nightly_source(env), "Unexpected build commit.")
        release = find_draft(tag, nightly=True)
        if not release:
            release = api("", "POST", tag_name=tag, name=f"Ditto {tag}", target_commitish=sha,
                          body=f"Experimental build from {sha}.", prerelease=True, draft=True, make_latest="false")
    else:
        release = find_draft(tag)
        require(release and str(release["id"]) == env["DRAFT_ID"], "Stable draft changed during the build.")
    require(release["draft"] and release["target_commitish"] == sha, "Draft does not match the build.")
    subprocess.run(["gh", "release", "upload", tag, "--clobber",
                    *(str(folder / name) for name in digests)], check=True)
    path = f"/{release['id']}"
    current = api(path)
    require(current["draft"] and current["prerelease"] == nightly and current["tag_name"] == tag
            and current["target_commitish"] == sha, "Release changed during upload.")
    actual = {a["name"]: a.get("digest") for a in current["assets"] if a["state"] == "uploaded"}
    require(len(current["assets"]) == len(digests) and actual == {name: f"sha256:{digest}" for name, digest in digests.items()},
            "GitHub did not confirm the exact asset set and SHA-256 digests. The draft was kept private.")
    api(path, "PATCH", draft=False, prerelease=nightly, make_latest="false" if nightly else "true")


if __name__ == "__main__":
    command = {"plan": plan, "resolve": resolve, "publish": publish}[sys.argv[1]]
    command(os.environ, release_tag(os.environ))
