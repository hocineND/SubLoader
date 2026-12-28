# Updates and release distribution

## Download an update

Open **Settings → About → Check for updates**. This sends a manual, unauthenticated request to the SubLoader GitHub releases API. No provider keys are sent. There is no background polling.

- **Stable** selects the highest published non-prerelease version above the installed version, using numeric `vMAJOR.MINOR.PATCH` tags.
- **Development** is opt-in. It accepts a prerelease named `dev-<original run ID>-<40-character source SHA>` only for a newer run with a different source commit. A local build has an unknown commit and a run ID of zero.
- The check examines the most recent 100 releases. Drafts, legacy SubHunter packages and releases missing a required asset are ignored. The two assets must have distinct positive GitHub IDs, the exact names below, a size between 1 byte and 128 MiB each and GitHub SHA-256 digests.

Choose **Download installer** for the per-user setup program or **Download portable** for a standalone executable. Select a local NTFS folder. The client requests the asset by ID over HTTPS and accepts GitHub's direct response or a limited number of redirects to its release storage hosts. It stages the bytes in the selected folder, verifies their length and SHA-256, preserves the Windows Internet zone and creates a new, versioned filename. If that filename already exists, choose another folder. Cancellation may wait for the current network read.

SubLoader never runs a downloaded file or replaces the running application. A checksum confirms the bytes match GitHub's metadata. It does not authenticate the publisher. Both files are unsigned. Respect Windows security warnings. Automatic installation remains blocked pending signature, rollback, architecture, unsaved work and failure-recovery review.

## Prepare a release

Publication remains on hold while the [security review](security-review.md) and [Windows acceptance tests](windows-acceptance.md) are open. This procedure never grants clearance by itself.

1. Merge the reviewed source into `main`. The [Windows CI workflow](../.github/workflows/ci.yml) checks dependencies, builds and tests. Pushes to main produce the review package. A manual main run with the executable option enabled also qualifies. CI on a feature branch or a pull request cannot publish.
2. Download `SubLoader-Windows-x64` from that successful main run. The review package contains `subloader.exe`, `SubLoader-Setup-x64.exe`, `Cargo.lock`, `BUILD.txt` and `SHA256SUMS.txt`. Verify all four listed hashes, the x64 build identity, source commit, run, installer lifecycle and Defender results. Preserve the original manifest bytes. Compute the hash of the manifest itself with `Get-FileHash SHA256SUMS.txt -Algorithm SHA256`.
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
