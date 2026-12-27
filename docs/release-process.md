# From change to release

1. Inspect the affected workflow against main. Record the expected result and link any defect ID.
2. Run cargo check --all-targets and cargo test for code changes. Check the Windows workflow on the candidate SHA. For docs review links, diagrams and source claims.
3. For application builds, obtain the SubLoader-Windows-x64 artifact from a main build, a manual executable run or a push with the [test-exe] marker. Record the exact SHA.
4. Repeat relevant [acceptance tests](acceptance-tests.md) on Windows. Include manual credential persistence, migration, live providers and backdrop checks when affected.
5. Record user acceptance and unresolved limitations. Review the diff, integrate through a PR and verify the resulting main build.
6. Update the changelog and release notes. Confirm maintainer approval, tag and executable identity before publication. A successful CI artifact alone does not establish a published release.
