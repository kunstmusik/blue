# Design: Mixer controls on shared Scores

## Electron UI reference

Behavior reference at `980907bf8`: `packages/blue-app/src/main/shared-project-playback.ts` (gate publisher, `fenceMixerFixedValues`, `orderedGateWrite`) and `packages/blue-app/src/main/mixer-mute-solo-runtime.ts`. No control, layout or text changes in GPUI: the Mixer strips, meters, knobs and pause controls keep the appearance recorded in earlier matched captures, so no new screenshot is needed. The visible difference is that these controls act on a running shared Score and that shared-only actions, such as Pause and live note moves, become available for projects with a mixer.

Intended differences:

- Electron's shared session also hosts live effect inserts and routing revisions. Rust keeps those on the ordinary path. A Scheduled candidate already skipped the live mixer startup, so those projects lose nothing. A Track audio Score that qualifies for a live mixer startup, which needs stereo output with panning off, keeps the ordinary writer.
- Electron accepts several instruments and project automation. The Rust shared profiles keep their existing limits.

## Constitution and license review

Original Rust inside the existing GPL-3.0-or-later scope, following Blue's own Electron and C++ sources. No new dependency, asset, Node use, wire format or C++ change. Rechecked Principle III: committed edits stay in project history and cancelled previews restore. Rechecked Principle IV: one owner per performance, and observations belong to the active run. Rechecked Principle V: failing tests first, with opt-in PCM checks on the real engine.

## Current behavior

`prepare_scheduled_score_with` already admits one dry source strip into Master, exports the same `gk_blue_auto*` channels, gate banks and panner modes as ordinary playback, and qualifies seeds. `prepare_input_with_plan` already installs a control and gate catalog on the same shared host, and the powered input worker already drains `Delivery` against it. Only three things stop a shared Score: `requires_ordinary_writer` in selection, an empty catalog in `start_scheduled` and `start_track_media`, and the seed comparison in `note_move_from`.

## Decisions

### Catalog

The ordinary `EnginePlan` stays the source of owners, channels, ranges and gate order, because the desktop already resolves edits against it. A shared start takes the plan and checks, before it launches anything, that document, revision, every parameter (identity, channel, name, value, range, resolution), the gate signature and the panner signature equal the shared startup's bindings. Channels are installed without automation. A mismatch is a programming error and is refused, not a reason to fall back silently.

### Selection

A shared candidate is eligible when the plan has no private controls, no enabled automation, is not looping and the catalogs match. The new predicate replaces `requires_ordinary_writer` for Scheduled and Track audio only. Stock keeps its present conditions. Clips keep the ordinary path for a mixer because their generator refuses one. Live Orchestra requires a disabled mixer, but its instrument can have manual controls. It stays eligible only as today, so an instrument with writable controls uses the plain Scheduled candidate.

### Delivery

The Player keeps `Live` for a shared Score and the shared workers drain the same `Delivery` once per poll. Order rules, the bounded queue, previews, seeds and failure text stay those of ordinary playback. Note moves and control edits are committed through different queues, so each keeps the other's document revision current: a control edit advances the schedule's observed revision and a note move advances `Live`. Pending control writes are flushed before a queued note move is published, so an older control is always heard first. A control committed just after the move can reach the engine a few milliseconds before it. Edits still pending when the Score completes fail as they do today.

While paused, control and gate writes still complete because the shared host keeps performing blocks. Note moves stay deferred.

A capability refusal falls back to ordinary playback with the same queue, so no accepted edit is lost.

### Note moves

`note_move_from` stays strict. A note move also skips the check that instrument seeds survive ten-decimal text, because its startup is discarded and the performer already holds the live value. Knob drags rarely land on such a value. The initial start keeps the check. Disabled automation curves are ignored for the same reason. A new step rewrites the candidate's manual seeds and gate initials to those of the applied startup with the existing initializer replacement, then requires the startup text and every binding to match exactly. On success the candidate takes the applied startup and signature. Any other difference is refused as before. Instrument knobs that expand into the body text are part of the structure and are therefore refused.

### Meters

The shared worker already publishes meters. Selection now passes `shared_meters` for these Scores and no ordinary manifest.

### Meter discard interval

The engine sends meter frames and command replies from one thread, so every frame of the previous transport is sent before the reply, but the two sockets deliver independently. After an acknowledged transition or an observed new run, the host retires readings and discards every frame it reads until a read that starts at least 30 ms later has finished. The engine publishes at most 36 frames per second, so 30 ms covers the interval, and discarding that last read covers frames that waited in the queue. Discarded frames still advance the sequence check. The cost is one or two missing readings after a transition.

### Send recovery

An opt-in test starts the routed fixture on the real engine with a large control period, fills the 128-entry native queue until Blue Engine answers Capacity during a preview, drains `Delivery` until restores succeed and compares the captured return level with the committed one.

### First routed Send preview

`workbench.rs` builds the pass state with `EnginePlan::live_state`, which knows no routed Sends, and only a later commit replaces it with the routing layout's state. `Player::preview` therefore refuses the first drag. `MixerStartup::prepare` will also prepare the routed state, and `Live` uses it once the worker reports that routing was admitted. An edit before admission refreshes the routed state for its revision. A fallback to fixed effects or ordinary mixing keeps the plain state.

## Testing

- blue-data: accepted note move after level, pan, knob and gate changes, and refusals for each structural difference.
- blue-host: catalog mismatch refusals before launch, scripted writes on Scheduled and Track audio sessions, paused writes, and frames delivered after the reply within and beyond the interval.
- blue-gpui: selection for each eligibility rule, interleaved control edits, note moves, undo and redo, previews, pause, completion with pending edits, and fallback.
- Real engine with captured PCM: level and mute on a Scheduled Score, the same on Track audio, a note move after a level edit, and Send recovery.
