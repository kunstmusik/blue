## Context

At 3ce76d7c3, Electron packages/blue-app/src/main/shared-project-playback.ts refreshes retained loops at wrap using the launch mode. The Rust refresh-clips-on-repeat worker already owns the latest snapshot and coalesces pending edits. The mixed profile introduced in 258c originally fixed all cells for the whole run.

## Decisions

After the initial graph is installed, requalify mixed numeric loops on committed changes through the same background worker. Check the complete bounded mixed profile against its installed layout, assignment identity, clock, recordings and non-loop notes. Refuse the batch if the fixed context cannot be established. Keep the previous graph sounding and surface the existing waiting notice. A valid Undo may restore eligibility. Check Playback still inspects the saved content independently of the active graph.

Publish only a changed numeric loop at its original instance. Pin the reader fields and media revision to the original publication while advancing graph revisions through the existing fence and receipt protocol. RuntimeScoreClips.cpp indexes prepared readers by private path, media ID, media revision and owner kind. Keep every reader present and unchanged so the engine can reuse them without loading more samples. No edit resolves, inspects or stages a source. Check the retained grant through dispatch. The usual fresh launch checks still validate the recordings.

Keep already accepted launches under the existing queue and wrap policy. Do not authorize new launches after a document edit. Stop and cancellation remain independent of the grant and retire this worker with its run. No live reader changes, one-shot replacement, startup edit replay guarantee or side effects on other transports. This narrower scope than Electron avoids reacquiring recordings or changing prepared ownership in response to a text edit.

## UI scope

No visible change. Existing Clips controls, waiting notice and Output report the outcome. The outstanding matched visual comparison remains with refresh-clips-on-repeat.

## Constitution and license review

Original GPL-3.0-or-later Rust changes and tests under LICENSING.md. Electron supplies behavioral reference only. No new runtime, build, packaging or Node dependencies, native services, helpers, assets or notice changes. Keep separate Cargo builds and the current macOS and Linux host boundary. Windows managed playback and physical device verification remain separate.

## Pending commands and mixed eligibility

Retirement of an engine command proves consumption. A quantized reservation can still have pending Tracks and its final receipt must use the graph revision that accepted it. Defer publication for every refreshable graph at both the desktop observation and the host snapshot immediately before dispatch. In RuntimeScoreSharedSession.cpp, adoptSharedTracks retains pending groups but effect stamps the revision active at the crossing. This affects synth and private Machine graphs too, even for edits on an unrelated Track. A crossing between observations must leave its receipt and clock for the next worker poll. Keep the original issued revision check. Continue servicing Ready, cancellation and Stop. Publish only the latest eligible edit after every reservation resolves.

Recheck the complete mixed graph even on managed-input edits. Blue Live creation and undo change eligibility without editing a Clip. Exercise the typed inverses and waiting state in ordinary Player tests. Use a paced desktop worker test for the queue, Player reconciliation, revision acknowledgement and Stop. Use separate host tests for Ready, quantized Stop All, reader continuity and measured PCM. These tests do not establish rendered UI or physical audio behavior.
