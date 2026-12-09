# Update distribution contract
Stable releases use vMAJOR.MINOR.PATCH; development prereleases use dev-<original build run ID>-<40-character source SHA>. Never move a development tag or replace approved assets.
Each eligible release contains subloader.exe and SubLoader-Setup-x64.exe, both with GitHub SHA-256 asset digests. A digest is integrity metadata, not a publisher signature.
The client checks manually, without a token, and ignores old release formats. A locally compiled binary has unknown build identity.
Publication requires review of exact executable and installer bytes (hashes, source commit, CI provenance, Defender analysis). Do not publish a dev release automatically from every successful Actions run. Use the already reviewed artifact, not a fresh rebuild.
Before enabling install: verify downloaded bytes against trusted release metadata; validate URL/size/architecture; secure staging; preserve settings and unsaved work; distinguish installed and portable; retain rollback; test failure recovery and Windows security behavior. No bypasses, no unsigned automatic execution until security review. No permanent service.
