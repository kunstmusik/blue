## Scope and ownership

The raw Score migrator runs after version and timing upgrades, before Track validation. Compare Java 3ca3f405 AudioLayerGroup, AudioLayer and AudioClip with the TypeScript migrate-audio-layers-to-tracks.ts baseline at 09373c60a. Reserve canonical IDs first, then allocate missing or colliding IDs in group and Track order. Validate wrappers before moving their children. Retain original paths. Keep the independent BSB error visible until its own compatibility decision.

## UI scope

No visible change. Use the existing XML diagnostic surface.

## Constitution and license review

Original GPL-3.0-or-later changes within Blue. Use existing project fixtures under their original terms and independent synthetic cases. Inspect issue attachments locally as data only, without incorporating third-party content or executing scripts. Preserve Principle IV. No new persistence, dependency, runtime, Node requirement, helper operations, native integration, notices, assets or packaging changes. No platform-specific behavior.

Unlike the TypeScript single pass, skip authored IDs even on later legacy rows, and skip existing mixer associations when generating IDs. Reject linked duplicates or trimming that would break a link. A generated ID must not silently take a named mixer channel.

Reserve Clips addresses and child-form associations too. For mixed or canonical Tracks preserve the existing Rust support for nested timelines and AudioFile, including resolved Instances. Warn that Electron cannot reopen these placements. A trial rejecting them broke the audio repair, live Machine and Zak regression suites. Continue refusing these payloads in launcher cells. Missing targets remain errors.
