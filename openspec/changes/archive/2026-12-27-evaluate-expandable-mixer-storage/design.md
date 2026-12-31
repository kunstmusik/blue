## Context

Sixteen reusable positions are a limit of the current host and generated runner design. A longer logical table alone cannot establish safe compilation or reuse beyond it. Compare `packages/blue-app/src/main/live-mixer-reconciliation.ts`, the shared playback evidence and the Mixer gesture matrix.

## Goals / Non-Goals

Prototype an opt-in native test configuration with more than sixteen separately initialized runtime positions. Keep the shipping protocol and bank unchanged. Measure cold preparation, publication and reclamation, memory, deadline behavior, repeat churn and refusal under a fixed resource ceiling.

## Decisions

Use real Csound, silent audio and known test processors. Separate new source or compiler allocations from position count and logical tokens. Check the adoption boundary, independent state, cancellation, stale requests, reuse and safe failure. Record the decision and remaining platform and performance evidence before any production proposal.

## Risks / Trade-offs

This experiment goes beyond Electron. Do not expose unqualified capacity to a customer or assume safe live array growth or rebinding. Keep timing opt-in. Preserve default ABI, release artifacts and fallback behavior.

## UI scope

No visible change. Reuse the existing controls. Report typed actions, simulated input and measured PCM separately.

## Constitution and license review

Original native tests in the MIT engine scope with the existing dynamically loaded Csound runtime. No new dependency, copied asset, XML shape, runtime Node use or grant. Keep experimental targets separate from shipping artifacts. Keep script and hardware execution opt-in.
