# Smart Sync review workflow

The approved requirements are in [next-batch.md](next-batch.md).
This development snapshot retains fitted timing when an uncertain local
text proposal is unchecked. Manual accepted groups become trusted anchors.
The editor shows pending review groups in amber in the dual grid and timeline.
Select a group, filter review/unmatched/all, navigate it, accept or reject it,
or classify the editable group and apply the preview. Reject retains the fitted
baseline, not a mixture of the original and corrected time systems.

Right-click an unstyled reference cue and choose **Split reference text only**.
The original reference interval and file remain untouched. Two clickable halves
can be dragged to consecutive editable cues; the complete group shares the
original outer boundaries, with internal target timing proportionally mapped.
The first fragment link is staged until the second is matched. An existing line
break is preferred, otherwise the nearest word break is used. Styled cues and
arbitrary multi-fragment/caret splits are not supported by this first version.
An explicitly confirmed shared-time group is persisted with the existing match
book. Standalone unconfirmed text splits are session-only. The internal boundary
is estimated, not measured.

The Review actions support accepting proposed splits/merges and rejecting them
without deleting wording. A direct structural edit or manual link exits the
current preview (the tooltip states this). Re-run Smart Sync after manual edits.
Apply desired existing review decisions first if they must be retained. Whole
editable groups can be classified as dialogue, sound, score, lyrics, speaker
label, on-screen text or other SDH. Mixed-cue fragment-level classification is
not implemented in this snapshot. Sound/music-only cues may remain unmatched;
lyrics and translated on-screen text are dialogue-like for alignment. Per-track
SDH overrides are stored locally against a content fingerprint and remembered
when the same track is reopened, separately from download metadata.

Artwork is stored by validated URL and size class in a persistent local PNG
cache shared with the search picker. Previously downloaded artwork works when
offline. Settings shows size and offers Clear / refresh. New cache writes stop
at approximately 256 MiB until cleared. Cache keys follow validated artwork
URLs; a changed URL can trigger a new fetch. No extra metadata or credentials
are sent by the disk cache.

ZIP/provider metadata, best-match ranking and the unified editor introduced in
the previous dev batch remain available. No claim is made that the screenshot's
exact German pair has been fixed without reproducing it. Native Rust regression
tests and a locally cross-built Windows executable are the initial checks;
the Windows CI package and hands-on runtime verification remain required.
