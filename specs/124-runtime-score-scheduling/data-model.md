# Data Model: Runtime Score Scheduling

## Ownership and lifetime

| Entity | Owner | Fields and lifetime |
| --- | --- | --- |
| **Authored Score and history** | Electron main | Existing BlueData graph, document session and committed revision. Saved in the existing project as appropriate. Edits and undo/redo keep their existing history semantics. |
| **Source occurrence** | Main identity resolver with portable compilation | Session-scoped project placement key, source-note identity and ordered derivation path where the supported generator expands it. Copies for history and preparation preserve it. Duplicated objects or replaced notes get independent identities. |
| **Compiled event** | Portable compiler | Source occurrence, stable order, authored target, typed p-fields and project-coordinate onset/end with time semantics. A qualification result describes which effective dependencies and behaviors are covered. |
| **Prepared revision** | Main until handed off, then Blue Engine | Document and orchestra generations, candidate revision and expected applied predecessor, complete event and timing snapshot, event eligibility and automation, dependency evidence and end policy. Immutable after handoff. |
| **Project transport** | Native performance thread | State, project play position, engine frame anchor, mapping revision, play range, half-open loop range and pass. The engine frame clock only advances through successful blocks. Project position can seek, freeze or wrap. |
| **Trigger attempt** | Blue Engine | Nonzero ID unique in the engine session, event key, source owner, accepted revision, project pass and dispatch frame. Lifecycle includes rejected, pending, associated and failed. A fresh attempt gets its own ID. |
| **Voice activation** | Csound | Opaque lifetime-safe handle. The handle identifies an owner, reset epoch and activation generation. Blue retains its association and observed state. Sounding, releasing and finished are distinct. |
| **Application status** | Main projection from preparation and native status | Active playback path, requested/accepted/applied revision, transport and diagnostic context. The renderer receives this as typed serializable state. |

## Validation and relationships

- An active session has one accepted orchestra generation and at most one adopted score/timing revision. A valid new revision covers the complete effective Score or the full invalidation set if delta publication is later supported.
- A compiled event key belongs to a single source occurrence and derivation. Runtime matching uses authoring provenance. Positional array indices, pitch and timing do not uniquely identify authored events.
- Each event carries its supplied count and up to 32,767 finite binary64 p-fields including `p1`–`p3`. All fields from `p4` through the last participate in live-edit matching. The encoded revision shares one 4 MiB budget across events, timing, automation and headers. Initial execution accepts only qualified finite numeric events and positive durations. A supported project resource can load even when its generated events are ineligible for runtime execution.
- Native bindings validate finite timing, ordering, ownership and reference consistency before admission. A reserve/check/adopt operation accounts for live, releasing and pending work plus retained outcomes. No candidate becomes partially active.
- Each trigger can resolve to an exact activated voice or a terminal no-voice outcome. Qualified first-release events are independent finite activations. Handle reuse increments the activation generation. Future tie support would require an explicit relationship from several triggers to one activation.
- Source identity distinguishes Score-owned events from unrelated input and infrastructure. A future Clips source can add its own ownership qualifier through the same scheduler boundary. Project Tracks and legacy Blue Live Sets keep their existing authored identities and separate meanings.
- A stopped or superseded session invalidates its prepared revisions and stale requests. A releasing activation stays tracked until terminal observation or an authoritative owner reset. No trigger, handle, prepared revision or runtime status enters XML or history.

See [Engine Runtime](contracts/engine-runtime.md), [Blue Score voice host](contracts/blue-score-voice-host.md) and [Playback Lifecycle](contracts/playback-lifecycle.md) for transitions and failure behavior.
