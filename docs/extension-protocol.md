# Extension protocol v1

[Protocol definitions](../src/extension_protocol.rs) describe data only. The Extensions page cannot discover, install or execute plugins.

A manifest identifies an extension with 1–80 lowercase ASCII letters, digits or hyphens, a nonblank name up to 128 bytes and capabilities such as Translate.

A handshake precedes Ready. A Translate request carries an ID, source language, target language and ordered text array. A response reports Translated or Error.

Before enabling a runtime, test incompatible versions, malformed manifests, mismatched response IDs, missing translations and worker termination. Define permissions and model storage before distributing executable extensions.
