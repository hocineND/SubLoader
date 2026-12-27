# Storage and privacy

| Data | Boundary |
| --- | --- |
| Preferences | %APPDATA%/SubLoader/settings.json. First use can import the previous SubHunter-RS file while retaining it |
| Provider API keys | Windows Credential Manager under the legacy service identifier |
| GitHub read token | Optional session-only access for manual update checks |
| Offline databases | User-selected read-only SQLite files. Up to 300 results |
| Online queries | Enabled provider searches send query data to selected services. Update checks contact GitHub separately |
| Extracted archives | Supported SRT, VTT, ASS, SSA and SUB entries. Limits of 2,000 entries, 4 MiB per file and 32 MiB total |

Use a fresh destination for unfamiliar downloads. Report failures with synthetic text and redacted paths. Never attach credentials, a settings dump or private databases to a public issue.
