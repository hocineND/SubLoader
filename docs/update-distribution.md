# Updates and release distribution

## Download an update

In **Settings → About**, choose **Stable** for published releases or **Development** for prereleases and Windows test builds from `dev`. Switching channels turns off automatic updates. Both background options default to off. Checks request public GitHub metadata without credentials, subtitle data or provider keys.

| Mode | When SubLoader checks | What happens when it finds an update |
| --- | --- | --- |
| Manual (default) | Select **Check for updates**. | Choose **Download update**, then **Install update** and confirm. Complete Setup with **Launch SubLoader** selected to reopen. |
| **Check GitHub at startup** | Once when you open the app. | **Review** opens About. **Dismiss** leaves your work intact. You control download and installation. |
| **Automatic updates** | Immediately when enabled, at startup and every six hours while open. | SubLoader downloads and verifies the installer, counts down for 30 seconds, then upgrades and reopens. **Check for updates** follows this mode too. |

Automatic installation waits for active tasks to finish, unsaved edits and previews to clear, and SubLoader to have focus. Choose **Install now** to skip the countdown or **Later** to postpone for this session. Windows may still ask for confirmation. Installers are unsigned. Respect security warnings.

### Upgrade an older copy

If **Automatic updates** is missing, install a reviewed build with this option once. If your copy only links to GitHub, you can get a public test package without signing in.

1. Pick a successful [Windows build on dev](https://github.com/hocineND/SubLoader/actions/workflows/ci.yml?query=branch%3Adev) that includes the updater. Find its `SubLoader-Windows-x64` entry in the [public artifact list](https://api.github.com/repos/hocineND/SubLoader/actions/artifacts?name=SubLoader-Windows-x64). Match the run ID and source commit and check that the artifact has not expired.
2. Replace `ARTIFACT_ID` in `https://nightly.link/hocineND/SubLoader/actions/artifacts/ARTIFACT_ID.zip` with that entry's `id`. Compare the ZIP's SHA-256 with GitHub's `digest` before extracting. In PowerShell, use `Get-FileHash .\ARTIFACT_ID.zip -Algorithm SHA256` with your downloaded filename.
3. Check the commit and run in `BUILD.txt`. Compare the installer hash with `SHA256SUMS.txt`. Stop on any mismatch. Follow the [security review](security-review.md) and respect Windows warnings.
4. Run `SubLoader-Setup-x64.exe`. Reopen **Settings → About**, verify the installed commit, choose the channel and enable **Automatic updates**.

### Why a newer build may have the same version

Stable looks for the highest published, non-prerelease numeric `vMAJOR.MINOR.PATCH` above your installed version. Development compares the original GitHub Actions run ID and source commit. A newer run with a different commit can appear even when the version still says 1.0.0. Rebuilding the same commit does not trigger an alert. Local builds without a known run or commit can see the latest package in About without a newer-build claim.

- **Test builds** are unsigned review artifacts. The app cross-checks the 20 most recent successful `dev` runs and up to 100 matching repository artifacts. It requires a completed SubLoader Windows CI push or manual run from the same repository and a matching, unexpired `SubLoader-Windows-x64` package. A commit alone, a failed job or an expired artifact cannot trigger the notice. If a source fails, the other source can still show results.
- **Published releases** are checked among the latest 100 releases. A development prerelease uses `dev-<original run ID>-<40-character source SHA>`. Drafts, legacy SubHunter packages and releases missing a required asset are ignored. The installer must have a positive GitHub ID, a unique filename, a size between 1 byte and 128 MiB and a GitHub SHA-256 digest.

### Verification and installation

Published installers come from GitHub. For public Windows test packages, the app requests the exact artifact ID from nightly.link. This service sees the request and may be rate limited. No account, token or subtitle data is sent. GitHub supplies the expected size and SHA-256 independently. The app verifies the ZIP, checks `BUILD.txt` against the selected commit and run, and extracts only the manifest-verified installer.

Setup is staged in a fresh updates folder beside settings with the Windows Internet zone preserved. SubLoader rechecks the file and closes only after Windows accepts the launch. Manual installation uses the wizard. Automatic installation uses `/SILENT /SP- /NORESTART /NOCLOSEAPPLICATIONS /SUBLOADERUPDATE=1` and reopens SubLoader after upgrading an existing copy. If you cancel Setup, reopen the previous installation manually.

Checksums verify file integrity. The optional Windows CI smoke test downloads and verifies the previous public package without launching it. Inspect the step separately because a third-party outage does not block creation of a new test package.

## Prepare a Windows test build

Use **Actions → Windows build → Run workflow**, select `dev` and enable the executable option. Alternatively, finish the batch on `dev` with `[test-exe]` in the push's head commit message. Unmarked pushes run Windows compilation checks and Rust tests only. A routine push cannot cancel an installer run. These builds do not publish a release or qualify for promotion.

Pull requests targeting `main` and manual checks also run the release policy tests and dependency audit. A scheduled run every Monday at 05:17 UTC runs only the policy tests and dependency audit on the default branch once this workflow reaches `main`. Every requested package runs the installer replacement and uninstall checks. On `dev`, a separate nonblocking smoke test checks anonymous download of an existing package.

## Prepare a release

Publication remains on hold while the [security review](security-review.md) and [Windows acceptance tests](windows-acceptance.md) are open. This procedure never grants clearance by itself.

1. Merge the reviewed source into `main`. The [Windows CI workflow](../.github/workflows/ci.yml) checks dependencies, builds and tests. Request the review package with a manual main run with the executable option enabled or a main push marked `[test-exe]`. CI on a feature branch or a pull request cannot publish.
2. Download `SubLoader-Windows-x64` from that successful main run. The review package contains `SubLoader-Setup-x64.exe`, `Cargo.lock`, `BUILD.txt` and `SHA256SUMS.txt`. Verify all three listed hashes, the x64 build identity, source commit, run, installer lifecycle and Defender results. Preserve the original manifest bytes. Compute the hash of the manifest itself with `Get-FileHash SHA256SUMS.txt -Algorithm SHA256`.
3. After independent approval, merge the release notes at `docs/release-<tag>.md` and the review record at `docs/release-clearance-<tag>.md` into main. Include the evidence and these four lines exactly once, replacing the placeholders. Use lowercase hexadecimal hashes.

```text
Approval: approved
Commit: <40-character reviewed source SHA>
Run: <decimal GitHub Actions run ID>
Manifest-SHA256: <64-character SHA-256 of SHA256SUMS.txt>
```

4. Create a new tag **on the original reviewed source commit** after those records are on main. A version tag must match the Cargo package version. Versions below 1.0.0 and approved development tags are prereleases. Never move a tag or replace approved assets.
5. The [release workflow](../.github/workflows/release.yml) checks ancestry, the tag, approval, CI run identity, manifest and exact file bytes. It runs the full dependency audit on the reviewed lockfile. Only the final publish job has write permission. It uploads the original five files and uses the reviewed notes. An expired artifact, mismatched hash or failed audit blocks publication. If the artifact expires, a new main run requires a fresh review.

The policy scripts use Python 3.11 or newer on the runners. Run their offline tests with `python -m unittest discover -s .github/scripts -p "test_*.py"`. They use fixtures and do not build, tag or publish the app.
