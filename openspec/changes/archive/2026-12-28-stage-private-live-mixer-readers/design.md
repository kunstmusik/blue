## Context

Electron exercises correction of a missing Master Pre sample in packages/blue-app/src/main/live-mixer-playback.integration.test.ts. The Rust engine, capture and model boundaries have been checked independently in 309f–h.

## Decisions

Bind the typed capture to the exact requested name, sample rate and eligible candidate. Require current pass and desired revision. Use the single fixed reader program with an initial string port containing only a private staged path. Preserve label-only selectors. Bound private file count and bytes over the session, pin identity for cleanup and check cancellation, source and grant before adoption. No general-purpose file or Csound API. Preserve the existing receipt and retirement rules.

## Risks and verification

Check mismatch, stale grant or source, refusal followed by correction, adoption and audio on the same held stereo input. The reader is a frozen copy, never a live link to the original. Keep active copies until child exit. Test cleanup and bounds separately. Revert by removing the new publication entry point while retaining the model's default refusal.

## UI scope

No visible change. GPUI grant acquisition and playback scheduling are separate.

## Constitution and license review

Original code within the existing Rust host license. No external assets, dependencies, new OS APIs or package changes. Check supported path handling and keep unverified platforms explicit.
