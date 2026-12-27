## Context

Phase 252f follows the Phase 166 standalone syntax check. Export serializes the placement under the source context. The separate resource reader uses default timing. Parsing alone misses valid but different beat positions.

## Electron UI reference

At a2463a01b, packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx places Export… below the two color actions. ScoreTimeCanvas.tsx:1617 passes placement XML to packages/blue-app/src/main/main.ts:5767. The standalone loader in packages/blue-app/src/shared/score-object-file.ts validates syntax and rejects Instances. Export writes the original string. Import resolves the duration using the destination context and the canvas chooses the insertion beat. Java at 3ca3f405, blue-core/src/main/java/blue/soundObject/SoundObjectUtilities.java, lines 40–54 and 72–94 similarly stores and loads authored fields. Keep the existing dark Score menu, Body 13/16 text and focus behavior. Intentionally use the existing Cannot export SoundObject warning in place of a save picker when timing would shift. No new control or accelerator. Compared captures of the sine fixture in dark mode on macOS at 2× display scale, 1200×768 at 100% and 900×650 at 120%. The menu and placement comparisons cover bar-two starts in 3/4 and 7/8 and a nested PolyObject. See desktop-workbench Phase 252f evidence for the picker substitution and focus limits.

## Reference probe

Node 26.13.1 ran the Electron shared score-object-file.ts functions with the checkout's existing compiled @blue/data package. A single GenericScore used a BBT start, zero ticks, two beats and text i1 0 2 440 0.2. validateScoreObjectExport accepted all inputs. readResourceXml followed by getStartTime().toBeats(source) versus the default TimeContext gave 3 versus 4 at bar two beat one in 3/4 and 3.5 versus 4 in 7/8. Bar one beat six in 7/8 resolved to 2.5 and threw on the default map. Bar one beat one resolved to 0 in both. Replacing the duration with one BBT bar and passing source then default context to prepareScoreObjectImport returned 3 versus 4 and 3.5 versus 4 beats, retaining BBT. This probes the actual shared functions with local distribution data. The import comparison uses the application’s shared reader. Interactive import and physical file pickers remain unverified.

## Decisions

Keep raw placement XML for same-project operations. For a standalone file, reuse detached encoding and inspect every stored placement against the standalone 4/4 clock. Check positions as positions and durations and repeat points as spans. Include nested layers and retained originals. Track AudioClips are outside this file command. Preserve authored XML on success. Fail before the destination dialog without generating events, running scripts, editing a draft or changing history. Keep existing resource validation, stale-owner checks and exclusive publication.

## Risks / Trade-offs

A file lacks the project timing map. Silently flattening units would lose authoring intent. Reject a mismatch with the existing warning and leave conversion under composer control. Opening in a third, differently timed project can still reinterpret authored units. This check addresses the standalone reader only.

## Constitution and license review

Reviewed before and after design. Original GPL-3.0-or-later Rust and tests under the existing repository scope. Electron, TypeScript and Java are behavior references only. No transferred code, runtime, build, packaging, native service or Node dependencies, helper tasks, permissions, asset or notice changes. The portable model handles timing and the existing desktop picker owns publication.
