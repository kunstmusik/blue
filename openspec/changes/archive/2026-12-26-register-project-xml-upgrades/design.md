## Scope and ownership

Compare packages/blue-data/src/migration/upgrade-manager.ts and blue-constants.ts at 9cffd6638 with Java UpgradeManager and both project upgraders at 3ca3f405. ProjectDocument owns atomic replacement. Parse the source version once. Run raw shape checks and legacy instrument resolution before dispatch. The data crate owns a private ordered registry for 2.1.10 full scale and 2.3.0 Score layout. Preserve conflict detection for residual root objects and XML paths. Apply timing, Audio Layers, panning and time-state normalization by shape after version dispatch. Keep shared class loaders independent of root metadata. Preserve first-error ordering where malformed forms compete. See the [audit](../../specs/project-xml/migration-audit.md).

Canonical XML remains at 2.10.1 for project saves and Csound imports. Decouple the existing CSD banner. Missing versions start at zero. Parse preview and short forms as before. Future numeric versions still require supported structures and values. Do not stamp intermediate versions or introduce a new on-disk tag. Check order, unique thresholds and format coverage when adding a step. Exercise the registry as part of ordinary verification with independent input and save assertions.

## UI scope

No visible change. Existing project diagnostics and outcome types are preserved.

## Constitution and license review

Original GPL-3.0-or-later Rust and test inputs in the existing Blue scopes. References are behavioral only. No additional assets, dependencies, licensing, notices, packaging, native services, Node requirements or helper responsibilities. Reuse existing TypeScript and WASM comparison tooling. No grants or project execution.
