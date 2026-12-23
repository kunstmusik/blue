## Context

`prepare_clips` compiles notes ahead of time and gives them to the native launcher. The graph is limited to a fixed synth so that the plan stays immutable during the performance. Shared Score sessions already have live controls through confirmed channel owners (`keep-playback-during-control-edits`), and the ordinary compiler already handles instruments, effects and routing.

Electron prepares clips in `packages/blue-data/src/clips/clip-playback.ts` and publishes control changes through the shared session.

## Decisions

### Live controls first

The Clips worker acquires channel owners when it starts, in the same way as shared Scores, and drains the same live queue. Value edits, previews, undo and presets use the existing delivery. An edit that changes the graph keeps the existing rule for Clips. A control edit never ends the performance: a value that cannot be delivered stays in the project with the notice.

### Graph

The Clips graph uses the ordinary interactive orchestra compiler instead of its own subset. It accepts what that compiler accepts, except for material that needs a per-pass file, live input, or start-time automation of a clip. Each Track keeps its own instrument target. An unsupported part is refused with a message that names it, before any sound, and Score playback stays available.

Project automation of mixer and instrument controls follows the Score clock. In a Clips-only performance there is no Score clock, so enabled automation is treated as Electron treats it and the behavior is recorded in the evidence.

### Clip contents

Clips use the common Score generator with a clip-local time range. Time behavior, repeats, nested objects and note processors follow Score generation. Numeric notes must end within the clip, as now. Optional note fields of other instruments, ties and text fields follow Electron: accept what it accepts and refuse the rest by name.

Script clips use the project's existing command-line runtime permission. Without it the clip is refused before any script starts. Generation runs on the worker, is cancellable and has the existing event and output limits.

### Limits

The launcher's event, clip and voice limits stay. A graph over a limit is refused with the limit in the message.

## UI scope

No visible change. Existing Clips controls and messages are used.

## Testing

- Comparison of prepared clip events with Electron for each supported object type and processor.
- Data tests for each accepted graph part and each refusal.
- Worker tests: control delivery, undo, stale results, cancellation, script refusal and launch after a control edit.
- Opt-in Blue Engine PCM: two Tracks with different instruments, an effect and a Send; knob and fader edits on a sounding loop; scene launch, return to Score and Stop.

## Constitution and license review

- XML stays canonical and edits go through the existing typed operations and `ProjectHistory`.
- Playback stays on the private Blue Engine server. Scripts run only under permission that already exists.
- Existing GPL and MIT project sources only. No dependency, asset or C++ source changes.
