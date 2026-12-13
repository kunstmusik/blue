# Mixer routing state and ownership

## Project and session records

Keep existing Channel, Send, Effect and parameter objects. New records are detached projections with explicit lifetimes. Constraints in quotation marks are repeated in [tasks](tasks.md).

| Record and owner | Fields and constraints |
| --- | --- |
| Authored mixer, main BlueData | Display order, current name-based output and Send references, Pre/Post chains, parameters, automation, flags and selection-independent editor IDs. “One Master, unique nonempty subchannel names distinct from Master, outputs and Sends target Master or a subchannel, no self-edge or cycle including disabled Sends.” No Master outgoing route. Validate at edit time without changing legacy loading. |
| Strip, main session | Editor ID, role, optional source association, slot, incarnation, display name, output destination ID, two ordered sites, layout, controls and meter binding. “Identity survives rename and move. Copy and recreation receive fresh identities.” Source ingress order includes reserved Orchestra routes. |
| Entry, main session | Entry ID, parent strip and Pre/Post position. Effect carries Spec 130 owner, version, ports and width. Send carries destination ID, enabled, parameter and amount. “One site per entry, one owner per processor, finite Send amount in [0, 1].” Distinct taps to the same destination remain distinct. |
| Route plan, native session | Immutable source list, ordered live returns, retirement list, Master, outgoing edges, slot map, gates, control values, automation bindings, meter map and buffer layout. “At most 256 strip slots including Master, reserved sources and drains, 512 sites, 1024 effects, 1024 Sends and 2048 entries, further limited by negotiated capacity.” Include simultaneous reservations in capacity accounting. |
| Request, main and native mirror | Document, session generation, request ID, base audible revision, desired project revision, operation group, affected identities, dependency set, desired graph and acknowledgement. “Never reuse request IDs in a generation. Apply only against the confirmed base.” Native assigns first sample frame and order. |
| Binding, native and main mirror | Kind, logical owner, slot, incarnation, generation, revision, parameter or meter key and value. “Only the confirmed incarnation may consume a write or publish a meter.” Live initialization values belong to the candidate. |
| Retiring return, native | Previous bus identity and incarnation, frozen controls and gates, chain state, former destinations, removal frame and order, residual gain, final frame. “Zero new input, one outward contribution per former path, 10 seconds maximum including a final 10 ms fade.” |
| Verification record, test harness | Detached authored action, accepted identities, actual frame and order, source schedule, controls, distinct retirements and capture bounds. Never serialized to a project or interpreted as a user recording. |

Use session-local mappings from the existing editor identity helpers. Persist normal names and parameters only. Resolve a destination by its declared reference kind once. A display name resembling a snapshot ID cannot bypass target validation. Duplicate legacy targets or unrepresentable routes prevent dynamic admission. Allow repair and preserve ordinary load and save semantics.

## Transitions

| Owner and starting state | Event | Next state and cleanup |
| --- | --- | --- |
| Renderer, idle | Begin amount change | Capture host, document, entry identity, initial amount and gesture ID. Preview against that owner only. |
| Renderer, previewing | Pointer release, keyboard completion or valid commit | Submit one labeled project change if different. Consume completion once. |
| Renderer, previewing | Escape, capture loss, blur without commit, unmount, replacement or external change | Cancel before global shortcuts. Restore current canonical value on the still-valid owner, remove listeners and ignore late completion. |
| Main, confirmed | Accepted document commit, Undo or Redo | Retain before/after targets, group route dependencies and prepare against the audible base. Keep authored state independent even if live preparation fails. |
| Main, preparing or queued | Supersession, timeout or lost response | Cancel replaceable work. Inspect uncertain requests. If already claimed, consume the actual outcome before rebasing. Never publish an old candidate on a new base. |
| Native, prepared | Valid publish at audio block start | Claim once. Use that routing for all source audio in the block. Confirm ownership and receipts after successful completion. |
| Main, pending | Refusal or capacity exhaustion | Keep the prior mix and actionable affected-route feedback. Retry on correction, freed capacity or explicit restart. Undo to the audible state clears a pending difference. |
| Native, active return | Adopt removal | Transfer ownership to a single zero-input drain. Release immediately only when no future contribution is possible. |
| Native, draining | Undo before expiry | Reattach once at current time and consume the drain. Undo at or after expiry starts a fresh incarnation. |
| Native, retired | Last reader releases storage | Reclaim off audio thread. Invalidate controls, meters and aliases before reuse. |
| Session, any | Audio Off, terminal device loss, project change or shutdown | Invalidate generation, cancel preparations, release leases and tails, reset feedback. A detached panel closing cancels its preview only. |

Transport pause, Stop and parking follow the existing device lifetime. Time for tails advances in rendered samples. A stopped device consumes no tail time. A new session starts from the authored project. See the [engine contract](contracts/engine.md) for ordering and [editing contract](contracts/editing.md) for ownership.
