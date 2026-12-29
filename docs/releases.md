# Releasing Ditto

The two channels share a build matrix. Only a manual run of **Release Ditto** can publish a stable release. Merging the version PR alone does not publish anything.

## Repository setup

Enable GitHub Actions. In **Settings → Actions → General → Workflow permissions**, enable **Allow GitHub Actions to create and approve pull requests** so [Release Please](https://github.com/googleapis/release-please-action) can open its version PR with the repository token. The workflows use the built-in `GITHUB_TOKEN`. No personal token is required. Follow the [GitHub Actions settings guide](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository) if an organization policy controls this setting.

Protect `main` and require review for workflow changes. Anyone able to publish to this repository can distribute new code to installed apps. Public releases must remain readable without authentication.

## Stable

1. Merge changes to `main` using [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/). For example, `fix: restore audio after dictation` qualifies for a patch release.
2. Review the [Release Please](../.github/workflows/release-please.yml) PR. It updates the Cargo version, lockfile, changelog and [release manifest](../.release-please-manifest.json). Leave the PR open until the version and changes are ready.
3. Merge that PR. Open **Actions → Release Ditto → Run workflow**, select `main`, choose `stable`, and enter the exact new version without the leading `v`.
4. The [release workflow](../.github/workflows/release.yml) requests a draft from Release Please and builds the commit recorded in that draft. The tag becomes public with the release after all four jobs succeed and GitHub confirms the file digests.

If a build fails, the draft remains private. Run the same stable version again to reuse its pinned commit. If that commit needs a code fix, merge the fix and prepare a new version. Published versions cannot be overwritten by this workflow.

## Nightly

The scheduled run checks `main` daily at **04:17 UTC** and skips a commit that already has a published nightly. To build on demand, choose `nightly` in **Release Ditto** and leave the version blank.

Nightlies use `nightly-<workflow run number>.<attempt>`. They are GitHub pre-releases with `make_latest=false`. The stable channel ignores them. Keep the workflow's run history when changing workflow files so the nightly sequence keeps increasing.

## Distribution and updates

- Windows and portable Linux installations update from the raw native binary. The Linux tarball also includes license notices and preserves executable permissions.
- Both channels include `Ditto-linux-x86_64.deb` for Debian and Ubuntu amd64. The Linux runner builds the package with `dpkg-deb`, validates the desktop entry and simulates installation with APT. Stable uses the Cargo version. A Nightly such as `0.10.0~nightly.14.2` sorts before Stable `0.10.0`. Install newer packages with `sudo apt install ./Ditto-linux-x86_64.deb` because APT manages `/usr/bin/ditto`.
- macOS builds use separate Apple silicon and Intel runners. Each archive includes an ad hoc signed application, localized microphone usage descriptions and license notices. Distribution with Developer ID and Apple notarization requires the maintainer's Apple credentials.
- [The updater](../src/update.rs) reads the [GitHub release API](https://docs.github.com/en/rest/releases/releases), selects the matching platform, verifies the exact length and SHA-256 [asset digest](https://docs.github.com/en/rest/releases/assets), and stages the update in a temporary directory. The running session continues uninterrupted. Quit Ditto completely and reopen to use the new version. On Windows, use **Quit** in the tray menu.
- The GitHub release and its digest share the same trust boundary. Verification detects corrupted or incomplete downloads. It cannot protect against a compromised publisher. The release job also uploads `SHA256SUMS` for manual checks.
- Each binary follows its own channel unless the user has selected a pending channel switch. Distribution builds have automatic updates enabled by default. Source builds leave automatic checks off by default. The app needs write access to its installation directory. The updater contacts GitHub without transmitting audio or transcripts.
- On Windows, tray controls, login startup, system audio capture, media volume control and desktop glass use Windows APIs. Linux and macOS builds provide microphone dictation, history, file import, correction and the voice animations. On Linux, the global key and text insertion require X11. Debian and Ubuntu users need the `libxkbcommon-x11-0` runtime library.

## Local checks

Run `python3 .github/scripts/test_release.py` with Python 3.11 or newer from the project root. These tests simulate the GitHub API, including failed builds, mismatched digests and incorrect stable triggers. Use `cargo test --locked --lib --bins` on Linux or macOS and `bash tools/build.sh test --locked --lib --bins` in Git Bash on Windows.
