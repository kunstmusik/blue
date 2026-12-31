## Context

At c5198f586 the Electron patch in packages/blue-app/src/shared/project-editor/patch-score-time.ts converts a beat to a stored position. packages/blue-data/src/time/{time-utilities,time-position,tempo-point,tempo-map,time-context}.ts retain that coordinate and resolve it against the current meter. Java Blue 3ca3f40579c48a023299a68130d8ab6b9e950974 blue-core/src/main/java/blue/time/TempoPoint.java loadFromXML and saveAsXML also use a typed position and support a legacy beat. This is current project data, requiring no version upgrade or new standalone loader.

A TypeScript model probe at 48 kHz converted beat 5.12345 on both 60 to 120 and 120 to 60 BPM two-point maps. BBT and BBST reopened at 5.123958333333333 (119 ticks), BBF at 5.12. SMPTE stored TIME. Elapsed positions depend on the unresolved tempo map. In the rising case FRAME 245926 moved from 10.246916666666667 to 11.153106575963719 beats on reload with unchanged saved XML. The project loader installs the sample rate after loading the map. Keep TIME, SECONDS and FRAME unsupported until a separate decision on these dependencies. The probe exercised the model, without running the desktop dialog.

## Decisions

Use the shared typed position codec and meter resolution. Keep only non-beat musical coordinates alongside derived TempoPoints inside the private tempo settings. Resolve musical positions independently of the curve, enabled flag, sample rate and display. Compare retained coordinates when reconciling historical inputs. Validate source order without sorting, including after a meter change. Do not silently rewrite positions to evade invalid beats or collisions.

The existing replaceTempo wire format supplies only beats, BPM and curves. A retained position must still have its exact beat in the replacement, even if insertion changed its index. Otherwise reject atomically until an operation can express coordinate changes or removal unambiguously. A meter edit re-resolves those positions before geometry and publication. Replay uses the existing opaque inverse, retaining meter, tempo and geometry together. No importer or edit infers unit conversion from display text.

## UI scope

No visible change. This change affects the portable reader, writer, timing and validation only. The desktop still displays resolved beats.

## Constitution and license review

Original GPL-3.0-or-later Rust and test changes within the existing portable scope. TypeScript and Java supply behavior only. Preserve the existing MIT notice. No new runtime, build or packaging dependencies, Node services, platform integrations, copied material, permissions or assets. The existing live comparison harness remains test-only. ProjectDocument owns atomic publication, identity and inverse replay on native and WASM.
