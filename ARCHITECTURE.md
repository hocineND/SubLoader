# Runtime architecture

| Entry point | Responsibility |
| --- | --- |
| [main.rs](src/main.rs) → [app.rs](src/app.rs) | Start eframe, own UI state, route pages, poll worker replies and refresh the view |
| [search_ui.rs](src/search_ui.rs) → [workers.rs](src/workers.rs) | Collect query and source choices, dispatch searches and downloads, surface results |
| [storage.rs](src/storage.rs) | Prepare destinations, handle archives and allocate unique filenames |
| [tools_ui.rs](src/tools_ui.rs) | Collect input paths and options, request processing, show previews and guard editor changes |
| [preferences.rs](src/preferences.rs) | Persist user settings and coordinate credential storage |
| [theme.rs](src/theme.rs) | Resolve native appearance and widget styling |
| [updates.rs](src/updates.rs) | Manual release lookup |
| [extension_protocol.rs](src/extension_protocol.rs) | Define data exchanged with possible future extensions |

## Data boundaries

Search can read local SQLite databases or query enabled providers. Selecting a result starts a separate download path. A result row alone creates no subtitle file.

Tools use local input and in-memory results. Changing inputs invalidates the displayed result. Saving writes a new file. The editor adds a second boundary between a draft and applied in-memory cues.

Update checks are independent of provider credentials. See [privacy](docs/security-and-privacy.md) for storage details.
