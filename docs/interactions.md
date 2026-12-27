# Button and state reference

Baseline [source audit](audits/baseline.md). See the [map](information-architecture.md) for navigation destinations.

## Search and Library

| Control | Effect | Conditions or recovery |
| --- | --- | --- |
| Expand search / Collapse search | Show or hide query controls | Expand again to refine a query |
| Title, language, season, episode, provider | Set the next query | Select an available source. All removes the corresponding restriction |
| Search subtitles / Enter | Start lookup | Supply a title and configure a provider or offline index |
| Filter results | Narrow current rows locally | Clear to restore rows |
| Compact results / Card results | Change layout | No new search needed |
| Download subtitle | Use default destination or show folder picker | Wait until idle. Offline needs archive data, online needs online access. Cancel leaves results available |
| Library → Browse / Clear | Select or forget a database path | Clearing a path leaves the database on disk. Return to Search to query it |

## Tools

| Control | Effect | Conditions or recovery |
| --- | --- | --- |
| Tab, Browse…, Clear, Source encoding | Change operation or input | Inputs can carry between tabs. Changes invalidate preview. Canceling Browse keeps the previous path |
| Offset, −500, +500 | Adjust signed milliseconds | Regenerate preview |
| Top / bottom inputs | Set line order and independent encodings | Both files required |
| Format output selector | Choose destination syntax | Review styling loss before saving |
| Cleaning options | Toggle trailing whitespace, duplicates and sorting | Check modification counts |
| Sync reference and drift option | Estimate constant or changing delay | Use matching dialogue in the same language |
| Generate preview | Process configured input in a worker | Requires ready inputs and idle state. First 200 cues shown, full result exported |
| Validate subtitle | Show findings and totals | No export |
| Load subtitle | Open SRT in Editor | Resolve unsaved edits before reloading |
| Find, page arrows, cue row | Filter and browse 50 cues per page | Apply or revert a draft before changing cue |
| Previous / Next | Move to adjacent cue | Stops at boundaries |
| Apply / Revert | Validate and stage changes / reset current draft | Correct invalid times before applying |
| Save as SRT… / Save converted subtitle… | Create a new file | Finish draft first. Use the correct extension and unused name. Cancel keeps in-memory work |
| Discard edits… | Open confirmation | Keep editing cancels. Discard changes abandons unsaved work |
| Close window with edits | Show exit confirmation | Return to editor resumes. Discard and exit closes |

Unsaved edits guard tool switching, input replacement and reload. Sidebar navigation can leave the editor visible again on return.

## Settings

| Control | Effect and limits |
| --- | --- |
| General → Online providers / Providers → Online search | Change the same preference |
| Provider links / key fields / Save credentials | Open provider site, enter keys and persist in Windows Credential Manager. Keys also persist on leaving settings or normal exit |
| System / Light / Dark | Choose OS preference or fixed colors |
| Mica Alt / Compact controls | Request backdrop or change density. Solid fallback is available |
| Extract archives | Toggle extraction versus retaining ZIP files |
| Choose folder / Ask every time | Set or clear default destination. Cancel retains the old choice |
| Offline library | Same paths as Library |
| About → Source code / Report an issue / Fluent-egui | Open external pages |
| Include prereleases / token / Clear token | Configure release lookup and remove session token |
| Check for updates / View releases | Request release information or open releases externally. Installation remains manual |
