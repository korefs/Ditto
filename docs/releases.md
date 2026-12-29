# Releasing Ditto

Merging the Release Please version PR into `main` automatically builds a Nightly for testing. Only a manual run of **Release Ditto** can publish Stable. Both channels use the same platform matrix.

## Repository setup

Enable GitHub Actions. In **Settings → Actions → General → Workflow permissions**, enable **Allow GitHub Actions to create and approve pull requests** so [Release Please](https://github.com/googleapis/release-please-action) can open its version PR with the repository token. The workflows use the built-in `GITHUB_TOKEN`. No personal token is required. Follow the [GitHub Actions settings guide](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository) if an organization policy controls this setting.

Protect `main` and require review for workflow changes. Anyone able to publish to this repository can distribute new code to installed apps. Public releases must remain readable without authentication.

## Stable

1. Merge changes to `main` using [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/). For example, `fix: restore audio after dictation` qualifies for a patch release.
2. Review the [Release Please](../.github/workflows/release-please.yml) PR. It updates the Cargo version, lockfile, changelog and [release manifest](../.release-please-manifest.json). Leave the PR open until the version and changes are ready.
3. Merge that PR. Test the resulting Nightly from [Releases](https://github.com/korefs/Ditto/releases). Its description identifies the merge commit. Testing the Nightly is recommended, but the workflow does not enforce a wait.
4. When ready, open **Actions → Release Ditto → Run workflow**, select `main`, choose `stable`, and enter the exact merged version without the leading `v` (for example, `0.10.0`).
5. The [release workflow](../.github/workflows/release.yml) requests a draft from Release Please and rebuilds the commit recorded in that draft with Stable settings. The Nightly remains a separate pre-release. The stable tag becomes public with the release after all four jobs succeed and GitHub confirms the file digests.

If a build fails, the draft remains private. Run the same stable version again to reuse its pinned commit. If that commit needs a code fix, merge the fix and prepare a new version. Published versions cannot be overwritten by this workflow.

## Nightly

- **Automatic.** The workflow listens for a merged PR from this repository's `release-please--branches--main--components--ditto` branch into `main` that changes the release manifest. It builds the exact merge commit and skips a duplicate if that commit already has a published Nightly. Opening, updating or closing an unmerged PR does not publish anything. There is no daily schedule.
- **Manual.** In **Actions → Release Ditto → Run workflow**, select `main`, choose `nightly` and leave the version blank. This builds the selected tip of `main`, including any work merged since the last version PR. You can also use this to rebuild an existing Nightly.

Nightlies use `nightly-<workflow run number>.<attempt>`. They are GitHub pre-releases with `make_latest=false`. The stable channel ignores them. Keep the workflow's run history when changing workflow files so the nightly sequence keeps increasing.

## Distribution and updates

- Windows and portable Linux installations update from the raw native binary. The Linux tarball also includes license notices and preserves executable permissions.
- Both channels include `Ditto-linux-x86_64.deb` for Debian and Ubuntu amd64. The Linux runner builds the package with `dpkg-deb`, validates the desktop entry and simulates installation with APT. Stable installs `ditto` and Nightly installs `ditto-nightly`, each with its own launcher. Install newer packages with `sudo apt install ./Ditto-linux-x86_64.deb` because APT manages both executables.
- macOS builds use separate Apple silicon and Intel runners. Each archive includes an ad hoc signed application, localized microphone usage descriptions and license notices. Distribution with Developer ID and Apple notarization requires the maintainer's Apple credentials.
- [The updater](../src/update.rs) reads the [GitHub release API](https://docs.github.com/en/rest/releases/releases), selects the matching platform, verifies the exact length and SHA-256 [asset digest](https://docs.github.com/en/rest/releases/assets), and stages the update in a temporary directory. The running session continues uninterrupted. Quit Ditto completely and reopen to use the new version. On Windows, use **Quit** in the tray menu.
- The GitHub release and its digest share the same trust boundary. Verification detects corrupted or incomplete downloads. It cannot protect against a compromised publisher. The release job also uploads `SHA256SUMS` for manual checks.
- Each binary follows its own channel unless the user has selected a pending channel switch. Distribution builds have automatic updates enabled by default. Local Dev builds disable both manual and automatic updates. The app needs write access to its installation directory. The updater contacts GitHub without transmitting audio or transcripts.
- The installed build selects the profile. Stable retains `ditto-ditado`, Nightly uses `ditto-ditado-nightly` and Dev uses `ditto-ditado-dev`. Switching channels replaces the current executable and loads the destination profile on restart. To keep both installed, use separate folders. On macOS, rename the extracted Nightly bundle to `Ditto Nightly.app` before putting it next to `Ditto.app`.
- On Windows, tray controls, login startup, system audio capture, media volume control and desktop glass use Windows APIs. Linux and macOS builds provide microphone dictation, history, file import, correction and the voice animations. On Linux, the global key and text insertion require X11. Debian and Ubuntu users need the `libxkbcommon-x11-0` runtime library.

## Local checks

Run `python3 .github/scripts/test_release.py` with Python 3.11 or newer from the project root. These tests simulate the GitHub API, including failed builds, mismatched digests and incorrect stable triggers. Use `cargo test --locked --lib --bins` on Linux or macOS and `bash tools/build.sh test --locked --lib --bins` in Git Bash on Windows.
