## Scope and ownership

Compare Java Blue 3ca3f405 SoundObjectLibrary with the two ordinal interpretations in project/score.rs and the allocation cursors in sound-object-library.ts and obj-ref-map.ts. Test the safe integer boundary with sparse occupied IDs, subsequent inserts, aliases, copies and reloads. Keep ordinal resolution independent of generated keys. Compare typed frame numbers, version components, project PPQ and musical subdivisions to the current format. Accept default time bases once and reject ambiguous duplicates, unsupported time bases and lossy coordinates before replacing a project. Do not change MIDI file import.

Preserve IDs and dangling automation references before generating missing controls. Reserve both explicitly authored parameter IDs and layer references from the same source before reading the Mixer, Track and Arrangement. Keep indexes and allocation local to one read. Choose deterministic unused mixer IDs and alternate owner namespaces. An owner prefix that already appears on any matching parameter or X7 key is reserved as a unit, even if the final suffix differs. Test a later explicit owner and a missing target through reload, cleanup and private history. Exercise Frozen originals, Tracks, Clips and Blue Live when resolving project-library ordinals. Confirm precision-preserving time coordinates against the live Electron reader and keep custom PPQ out of the supported format.

In Electron use source identities only for resolving input references. Compare mixed anonymous and named declarations with both historical slot conventions. Check nested uses at their original declaration point before considering the next entry. Preserve explicit forward references. Skip unused ambiguous keys when publishing the completed external reference map. Generated lib_ strings belong only to the hydrated library and its next save. Resolve each source key to both an object and its permanent ID. Verify the linked Instance before serializing, after a history copy and in detached XML.

## UI scope

No visible change. Use existing load reports and history.

## Constitution and license review

Original implementation within each scope. GPL-3.0-or-later for Blue Rust and repository checks. MIT for Blue-owned TypeScript data code. Java and historical source are behavioral references. No copied third-party material, added assets, notices, licensing or inventory changes. No new runtime, build or packaging dependencies, Node requirements, native services or desktop helper responsibilities. Use existing parity tooling and keep raw inputs local. No new execution grants.
