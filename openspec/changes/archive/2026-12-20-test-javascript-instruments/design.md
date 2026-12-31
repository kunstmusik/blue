## Context

The desktop can author instrument scripts but cannot compile them for playback.

## Goals / Non-Goals

Compile the enabled JavaScript instrument in the authorized project session and preserve its generated orchestra text. Verify literal output, failure and recovery across independent compilations.

## UI scope

No visible change. The existing JavaScriptInstrumentEditor.tsx uses the Instrument, UDO and global tabs. The change affects compilation only.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Generated orchestra — When a granted instrument emits orchestra code, the desktop compile uses the result in the selected instrument.

Failure — When instrument generation fails, the user gets a diagnostic and the previous result cannot play.

## Constitution and license review

Original GPL-3.0-or-later host and desktop changes. Enable the native host’s existing pinned rquickjs 0.15.0 feature, including QuickJS-NG, in the desktop build. Ship both MIT notices from rust/licenses and verify the resolved dependency inventory. No Node dependency, helper operation or new service. Principle IV changes with explicit project-owner approval.
