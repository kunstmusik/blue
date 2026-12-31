## Context

Electron packages/blue-app/src/main/runtime-parameter-sync.ts registers the score law, boost and channel mode against compiled panner bindings. Its runtime-parameter-sync.test.ts checks all three strip families. Rust project/csd/orchestra/routing/pan.rs already emits Balance, Stereo Pan and Dual Pan with those controls. The Rust manual writer carries position, width and left and right values, but omits the mode, law and boost. Existing offline checks and the host Balance probe leave those changes during a held note untested.

## Goals / Non-Goals

Hear supported edits without restarting a healthy ordinary stereo Score pass. Preserve the existing profile decision, controls, typed history and automation. Panning enablement changes generated structure and still needs replay. No extension of negotiated routing, shared or launcher catalogs, device access, engine protocol or script capability.

## Decisions

- Keep the compiler's private startup seeds separate from ordinary parameter and automation identities. Resolve compiled ordinals once using each strip's level ID, then track changes by stable document key. A new strip cannot inherit another writer by name or position.
- Register the complete set only in ordinary playback within the existing channel limit. Defer unsupported changes without sacrificing the original pass. Decide at request creation. A shared request that falls back to ordinary on the worker keeps its conservative shared writer set until the next Play. This avoids retroactive admission of settings edited during negotiation. Do not rebuild CSD or add a separate unordered delivery path per gesture.
- The native host validates each panner value against its compiled discrete domain and rejects automation creation, replacement and removal before IPC. The worker retries a refused closing gate before raising gain. If a setting or gate remains unconfirmed when a pass ends, preserve its prior seed and leave queued corrections for the next real worker drain.
- Player owns one run. A matching preview lease overlays the current document revision until cancellation or publication. Use the existing ordered batch and receipt handling for history steps. A refused setting leaves the previous value audible and blocks gate openings until correction. Keep untrusted receipts terminal. A repeat verifies generation, owner, numeric domain and unique initializers before adopting confirmed values.

## Risks / Trade-offs

A swapped lane or restarted voice could have the right peak. Capture both outputs and compare complex amplitudes of the two held frequencies across edits. Separate invalid user inputs, simulated delivery refusal, actual paced PCM, and physical observations. Shared, routed and unsupported profiles must retain explicit next-Play behavior.

## Migration Plan

No migration. Removing admission returns the three settings to next Play. Existing macOS, Linux and Windows managed transport and platform checks remain independent.

## UI scope

No visible change. Existing strip controls, settings, gestures and history remain the user entry points. Test actual Player delivery and preserve existing headless Mixer interaction checks.

## Constitution and license review

Original Rust in GPL-3.0-or-later scopes. Use existing Blue automation-gain and scheduled-parameter-mixer studies with disposable signal variants and the existing TypeScript behavior reference and MIT notices. No new dependency, Node requirement, native service, copied third-party source, asset, permissions or packaging change. Recheck after integration.
