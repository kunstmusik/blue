## Context

Electron packages/blue-app/src/main/live-routing-workflow.integration.test.ts exercises a writer targeting a named Subchannel through correction, Save As and restart. The Rust project-editing requirements refuse a deletion that would invalidate an authored reference. Preserve this intentional difference.

## Decisions

Check document rejection without creating a history entry. After correcting the reference, permit the edit but preserve any destination still needed by compiled code until the engine has acknowledged a replacement or restarted. Save As changes the file identity and savepoint only. Use explicit test-only capture paths. Exercise both a named blueMixerOut and a direct bus alias where supported.

## Risks and verification

Verify the former destination is absent after reload and a new run uses the corrected routing. Check retained graph identity and healthy performance during edits, history navigation, file state and fresh playback separately. Distinguish model evidence from actual Save As and recorded audio.

## UI scope

No visible change. Reuse existing controls and warnings.

## Constitution and license review

Original Rust tests and synthetic inputs. No new asset, runtime, host capability or permission.
