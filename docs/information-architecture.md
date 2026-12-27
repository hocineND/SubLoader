# Where each control leads

The menu icon switches between labeled and icon-only navigation. The current page stays open. Search is the starting page.

```mermaid
flowchart TD
  A[Sidebar] --> B[Search]
  A --> C[Library]
  A --> D[Tools]
  A --> E[Settings]
  A --> F[Translate or Extensions]
  F --> G[Information only]
  E --> H[Offline library]
  H --> I[Database selection]
  C --> I
  I -->|Return to Search| B
  B --> J[Results]
  J --> K[Download]
  K --> L{Default folder set?}
  L -->|Yes| M[Write files]
  L -->|No| N[Folder picker]
  N -->|Choose| M
  N -->|Cancel| J
  D --> O[Tool tabs]
```

| Inside Tools | Next view | Output |
| --- | --- | --- |
| Timing, Encoding, Cleaning | Single-file preview | New SRT |
| Bilingual merge, Sync | Two-file preview | New SRT |
| Format | Conversion preview | Selected format |
| Editor | Cue list and draft | Applied cues in new SRT |
| Validation | Findings | Read only |

| Inside Settings | Destination |
| --- | --- |
| General | Online provider switch |
| Providers | Online search and API keys |
| Appearance | Theme, backdrop and density |
| Downloads | Archive handling and folder |
| Offline library | Same database selections as Library |
| Advanced | Information |
| About | Project links and update check |

[Button reference](interactions.md) · [Task flows](user-flows.md)
