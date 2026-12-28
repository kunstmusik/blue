## ADDED Requirements

### Requirement: Isolate a live private filter on Master Post

An ordinary Score pass with ordered routing and an initially empty rack SHALL admit one independent stereo Master Post effect that uses a private Classic a/ak butterlp definition on the left channel and passes the right channel through. The compiler SHALL validate the exact body, calls, positive literal cutoff below Nyquist, ownership and pass layout before emitting a stateful processor from typed values alone.

#### Scenario: Install and restore a filter

- **WHEN** a qualified effect is pasted during playback, removed and restored
- **THEN** the left signal is filtered, the right remains dry and restoration uses fresh state after confirmed removal

#### Scenario: Preserve the confirmed definition

- **WHEN** the definition changes, a dependency is ambiguous or the pass layout is incompatible
- **THEN** refuse the unsupported update without overwriting the previous processor or forwarding authored source to the live compiler
