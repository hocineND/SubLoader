# Task flows

## Create bilingual subtitles

```mermaid
flowchart TD
  A[Tools / Bilingual merge] --> B[Choose top and bottom SRT]
  B --> C[Set encoding per track]
  C --> D[Generate preview]
  D -->|Read or parse error| C
  D -->|Success| E{Check text and timing}
  E -->|Wrong input| B
  E -->|Ready| F[Save as SRT]
  F -->|Cancel| E
  F -->|Name exists| G[Choose a new name]
  G --> F
  F -->|Success| H[Inspect file in player]
```

Top and bottom describe line order within one cue. A player controls placement on screen. Compare the exported file with the [test example](acceptance-tests.md) before diagnosing playback.

## Edit safely

```mermaid
flowchart TD
  A[Load subtitle] --> B[Select cue]
  B --> C[Edit draft]
  C -->|Revert| B
  C -->|Apply| D{Valid?}
  D -->|No| C
  D -->|Yes| E[Applied in memory]
  E -->|Continue| B
  E -->|Save as SRT| F[New file]
  C --> G[Close with changes]
  E --> G
  G -->|Return to editor| H[Resume session]
  G -->|Discard and exit| I[Exit without saving]
```

Reverting a draft keeps earlier applied changes. The discard confirmation affects the editing session. Forced termination can lose work.
