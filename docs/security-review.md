# Security review — v0.9.0 candidate

The Windows Defender detection reported on December 7, 2026 is unresolved. Do not treat successful CI or source inspection as clearance of the binary. Keep publication on hold until the exact artifact is identified and independently assessed.

Reviewed: extension discovery, fixed worker entrypoint and lifecycle, remote ZIP installation, explicit checksums, and package extraction. Portable ZIP names now reject Windows device names, alternate stream syntax, trailing dot/space and invalid path components.

Remaining: exact executable hash and artifact provenance, dependency advisory audit against resolved Cargo.lock, review of CI action pinning and permissions, external worker process-tree containment, package authenticity and Microsoft analysis. Workers are trusted executables, not sandboxed. Checksum verification alone is not publisher authentication. No antivirus exclusions, evasion or suppression are part of this review.
