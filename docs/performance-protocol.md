# Performance measurement

Proposed targets only. No measurements are recorded yet.

| Scenario | Target |
| --- | --- |
| Warm launch to responsive Search | ≤1 s |
| Settled idle working set and CPU | ≤100 MiB and ≤1% CPU |
| Sidebar selection to visible page | ≤100 ms |
| Merge two synthetic 2,000-cue tracks | ≤500 ms |
| Local action to visible feedback | ≤250 ms |
| Required persistent services or models | Zero |

Use a release build. Record commit, CPU, RAM, Windows version, scaling, power mode and tool used. Disable online search. Warm up once, then perform ten trials per action. Report median and worst elapsed time. Sample idle once a second for one minute after workers finish. Record average CPU and peak working set.

For merge, use two-second cues every three seconds with the second track delayed 100 ms. Measure from Generate preview to visible results. Preserve the same fixture and environment for comparisons.
