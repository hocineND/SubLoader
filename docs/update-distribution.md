# Updates and release distribution

## Download an update

In **Settings → About**, choose a channel and select **Check for updates**. To get one check when you open SubLoader, enable **Check GitHub at startup**. This defaults to off, including for existing installations. Checks request public GitHub metadata without credentials, subtitle data or provider keys. A startup notice offers **Review** or **Dismiss**. You can always return to About. There is no periodic polling or automatic download.

| Channel | What the check looks for | How to get the files |
| --- | --- | --- |
| Stable (default) | The highest published, non-prerelease numeric `vMAJOR.MINOR.PATCH` above your installed version. | Choose a release download in the app. |
| Development | Published development prereleases and successful Windows test packages from `dev`. | Download a published release in the app. For a test package, select **View test build on GitHub** and look under **Artifacts** while signed in. |

### Why a newer build may have the same version

Development builds compare the original GitHub Actions run ID and source commit. A newer run with a different commit can appear even when the version still says 1.0.0. Rebuilding the same commit does not trigger an alert. Local builds without a known run or commit can see the latest package in About without a newer-build claim.

- **Test builds** are unsigned review artifacts. The app cross-checks the 20 most recent successful `dev` runs and up to 100 matching repository artifacts. It requires a completed SubLoader Windows CI push or manual run from the same repository and a matching, unexpired `SubLoader-Windows-x64` package. A commit alone, a failed job or an expired artifact cannot trigger the notice. If a source fails, the other source can still show results.
- **Published releases** are checked among the latest 100 releases. A development prerelease uses `dev-<original run ID>-<40-character source SHA>`. Drafts, legacy SubHunter packages and releases missing a required asset are ignored. The installer must have a positive GitHub ID, a unique filename, a size between 1 byte and 128 MiB and a GitHub SHA-256 digest.

### Download a published release

Older builds that require both executables cannot detect installer-only releases. Upgrade once manually using the reviewed installer from the project releases page.

Choose **Download installer** for the per-user setup program. Select a local NTFS folder. The client requests the asset by ID over HTTPS and accepts GitHub's direct response or a limited number of redirects to its release storage hosts. It stages the bytes in the selected folder, verifies their length and SHA-256, preserves the Windows Internet zone and creates a new, versioned filename. If that filename already exists, choose another folder. Cancellation may wait for the current network read.

SubLoader never runs a downloaded file or replaces the running application. A checksum confirms the bytes match GitHub's metadata. It does not authenticate the publisher. The installer is unsigned. Respect Windows security warnings. Automatic installation remains blocked pending signature, rollback, architecture, unsaved work and failure-recovery review.

## Prepare a Windows test build

Use **Actions → Windows build → Run workflow**, select `dev` and enable the executable option. Alternatively, finish the batch on `dev` with `[test-exe]` in the push's head commit message. Unmarked development pushes skip the Windows job. These builds do not publish a release or qualify for promotion.

Older SubLoader versions check only Releases. To start using test build discovery, obtain the first updated build manually from [Windows build](https://github.com/hocineND/SubLoader/actions/workflows/ci.yml?query=branch%3Adev). Check the commit in About against the run. Follow the project security review and respect Windows warnings.

## Prepare a release

Publication remains on hold while the [security review](security-review.md) and [Windows acceptance tests](windows-acceptance.md) are open. This procedure never grants clearance by itself.

1. Merge the reviewed source into `main`. The [Windows CI workflow](../.github/workflows/ci.yml) checks dependencies, builds and tests. Pushes to main produce the review package. A manual main run with the executable option enabled also qualifies. CI on a feature branch or a pull request cannot publish.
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
