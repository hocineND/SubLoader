# Security review — v1.0.0 candidate

The Windows Defender detection reported on December 7, 2026 is unresolved. Do not treat successful CI or source inspection as clearance of the binary. Keep publication on hold until the exact artifact is identified and independently assessed.

Reviewed: extension discovery, fixed worker entrypoint and lifecycle, remote ZIP installation, explicit checksums, and package extraction. Portable ZIP names now reject Windows device names, alternate stream syntax, trailing dot/space and invalid path components.

Remaining: exact executable hash and artifact provenance, dependency advisory audit against resolved Cargo.lock, review of CI action pinning and permissions, external worker process-tree containment, package authenticity and Microsoft analysis. Workers are trusted executables, not sandboxed. Checksum verification alone is not publisher authentication. No antivirus exclusions, evasion or suppression are part of this review.

CI now generates a lockfile once per run and uses locked compilation, tests and release builds. The Windows test artifact includes the executable SHA-256, exact resolved Cargo.lock and compiler/commit metadata. CI installs cargo-audit and checks the same lockfile against RustSec; a failed audit fails the job. The audit tool itself is not version-pinned yet. These measures do not make builds reproducible across separate runs until a reviewed lockfile is committed, and do not determine whether the quarantined binary was malicious. The release tag must not be created before security clearance.

The first audit failed with seven advisories: six in zip 2.6.1 and one in libsqlite3-sys. Cargo.toml now requests zip >=9.0.5 within major 9 and rusqlite 0.43 (libsqlite3-sys 0.40). Audit is moved before compilation and artifact upload. No advisory ignores were added. Three unmaintained-dependency warnings remain to be reviewed. Confirmation requires successful CI on the updated dependency graph.

The updated zip/rusqlite dependency graph passed the Windows audit/build checks at commit 9a9c43d47971e9227b4f0650a35eef8d3f72288c. This does not resolve the Defender report. The optional installer is built from the same executable without packing or obfuscating it beyond standard Inno Setup packaging; it is unsigned. Both artifacts need independent assessment, and installer lifecycle tests are pending. The release workflow requires a reviewed clearance record before publication.

Feature freeze: the v1.0.0 candidate inherits the unresolved Defender detection and the acceptance gate. No security clearance has been recorded. Stable release publication must remain blocked until the exact distribution artifacts have been assessed. Do not waive this gate merely because the version changes.
