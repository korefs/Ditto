# Ditto security policy

**Keep vulnerability details private.** Please leave them out of public issues, pull requests, commit messages and screenshots.

## How to report a vulnerability

1. Open [Ditto's security page](https://github.com/korefs/Ditto/security). If **Report a vulnerability** is available, select it and follow [GitHub's private reporting guide](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/report-privately).
2. If that option is missing, [request a private contact](https://github.com/korefs/Ditto/issues/new?title=Private%20contact%20request&body=How%20can%20I%20contact%20a%20maintainer%20privately%20about%20a%20security%20concern%3F). **This request is public.** Send only the prefilled question. Wait for a maintainer to provide a private channel before sharing any details.

If you are unsure whether a bug could expose data or affect another application, use the same private process.

## What to include privately

- The affected version and channel (Stable or Nightly), or the commit if you built from source.
- Your operating system, CPU architecture and any relevant settings, such as the selected correction model or the Linux display session.
- What you expected, what happened and who could be affected.
- The smallest steps that reproduce the problem with synthetic audio, dummy text or a harmless test file.

Remove credentials, usernames, personal paths and unrelated content from logs. Do not send a copy of your `Ditados` folder, real conversations or a full desktop recording. Only test on systems and data you have permission to use.

## What to report here

Examples include audio captured after recording stops, transcripts sent to an unintended window, unexpected transmission of recordings, unsafe handling of imported files or models, and problems with the integrity of app updates.

For a recognition mistake, a translation issue or an ordinary UI bug, use the [contribution guide](CONTRIBUTING.md).

## Versions and disclosure

Reports are welcome for Stable, Nightly and source builds. If you found the issue in an older build, include its version. You can check [published releases](https://github.com/korefs/Ditto/releases) for newer builds, but you do not need to upgrade before reporting.

Please coordinate disclosure with the maintainers so affected users can get a fix or a workaround before technical details become public. Mention whether you would like public credit and which name to use.
