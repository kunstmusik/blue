## Context

At `a4997b267`, Electron's `packages/blue-data/src/blue-data/csd-live-routing.ts` maps tokens to authored Sends at both taps. `packages/blue-app/src/main/live-mixer-reconciliation.ts` distinguishes a scoped writer from a pending edit. Compare the chooser in `packages/blue-app/src/renderer/components/workbench/panels/mixer/MixerSendDialogs.tsx` and the [routing contract](../../../specs/132-dynamic-mixer-routing/contracts/engine.md). Rust allocates tokens and gate indices in flattened strip order. A single Send can move on the same source without changing either index. Multiple entries could permute them, so retain their existing fixed sites until qualified separately.

## Decisions

1. In blue-data, classify the authored Move Send and positioned move commands by resolved entry and strip identity. A tap change is a routing request only for a lone Send on a source. Project history still owns the edit and inverse. Projection checks the compiled shape independently. Neither an equivalent copy nor a Send arriving from another strip inherits the writer.
2. Use the existing `blueMixerRouteChainCount` opcode on the source Pre site. Save both input lanes, retain the stock fader, choose the saved or processed lanes per block and add once using the existing amount and gate ramp. Submix and multi-Send code stays fixed. Do not introduce another ramp. The engine already marks moves of enabled owners for one 10 ms correction at Master.
3. In blue-host, admit only the identical token moving between the two sites of a qualified source. Preserve strip, incarnation, ingress, revision, effect ownership and graph checks. Include sites in no-op comparison. A stale control refresh must match the acknowledged chains, including the latest accepted tap. Missing owners recover the confirmed site before gate recomputation, even after speculative projection. When a sibling arrives on a previously single-Send source, pin the original Send to its acknowledged tap while retaining its own controls. Include the pin in queue comparisons so removing the sibling can release it. An uncertain result uses existing status checks and pass retirement.
4. GPUI uses the existing ordered route queue and worker. A committed move invalidates older previews. Cancellation before commit leaves history and audio untouched. If publication is refused the last confirmed mix continues. The next valid request can retry. Ordinary playback keeps its compiled topology until Play. No new service, process, permission, callback, restart or audio-device access is required.
5. Use the existing live Send study with a −12 dB source and a held stereo sinusoid. Compare Pre and Post amplitudes, preview restoration, retargeting through two returns, disable and every sample of each correction against the preceding same-phase signal. Verify chooser history and paced silent receipt delivery separately. Keep concurrent voices, return lifecycle, dynamic allocation, automation, shared playback and physical checks open beyond this slice.

## UI scope

No visible change. The existing Mixer menu, destination chooser, keyboard shortcuts and playback notices remain the interaction surface. No layout or styling changes require new captures.

## Constitution and license review

Project history owns authored state, blue-data owns deterministic graph qualification, the desktop owns intent and blue-host owns admission and delivery. Principle IV keeps native runtime observations and cleanup scoped to the current managed performance. This is original Rust code and tests under Blue's existing GPL-3.0-or-later scope. The MIT TypeScript and native engine sources are behavioral references. Reuse the repository fixture without copying third-party material. No new Node requirement, expanded helper, build, runtime, packaging dependency, notices or platform binding. Check the existing silent test path on macOS and Linux where available and record Windows and physical gaps independently.

## Return lifecycle

The fixed set of strips and writers belongs to one pass. An added, removed or replaced return needs a fresh pass for new ownership. Existing destinations can be retargeted immediately, including a nested return. Validate both the confirmed sound and a new playback from the edited XML. Distinguish the latter from Electron's live Master fallback and fresh processor restoration in historical Spec Kit 132. A moved or missing owner cannot grant control to a same-name substitute.
