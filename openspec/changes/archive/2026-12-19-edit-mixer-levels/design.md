# Phase 58 — Mixer faders

## Context

Phase 57 gives each strip an addressable target. `apps/blue-gpui/src/workbench/mixer/view.rs` already draws the cubic level scale, and `project/csd/orchestra/processing.rs` already applies dB gain.

## Goals / Non-Goals

Make the existing fader and double-click readout editable. Keep this gesture local until acceptance and verify with an explicit render. Automated manual overrides, live writes and meters remain separate.

## Electron UI reference

The live reference was Electron at `75bf3afbd` with the same app and data sources as `a4abb4b42`. Used a disposable copy of `rust/crates/blue-data/tests/mixer-insert-study.blue` on macOS, 2×, Blue dark theme, maximized Mixer at 1200×768 and 100% zoom. The second screenshot shows the 900×650 mixer at 120% zoom. Playback was stopped.

Follow `packages/blue-app/src/renderer/components/workbench/panels/mixer/MixerLevelSlider.tsx`, `fader-taper.ts` and `ChannelStrip.tsx`. The centered vertical rail is between Pre and Post with LEVEL above, a horizontal cap and a two-decimal dB readout below. All three 0 dB caps sit at about 70% of upward travel, with different available heights for Master and routed strips. Use the existing Blue palette, active accent and focus ring.

## Decisions

1. Share one transform for paint and pointer math. For −96 ≤ g ≤ 12 use upward fraction ((g + 96) / 108)³ and inverse 108 × cbrt(p) − 96. Unity is 512/729. Scale a 24 px wide wrapper, 22 × 10 px cap and 12 px center insets. Usable travel in unscaled coordinates is max(60, height) − 24. Clamp pointer travel, guard zero height, and round changed drag values to hundredths. Preserve the exact original on no movement or return. Preserve finite legacy outliers until an explicit edit.

2. At press capture document, revision, strip key, presentation, pointer, geometry, rem, original value and fraction. Preview relative vertical motion without a jump. Reject a second pointer. One valid release commits. Escape before transport, lost capture, focus loss, resize, zoom, dock change, supersession and teardown restore canonical state. Do not replace a concurrent edit with the starting value.

3. Arrows step 0.1 dB and Shift arrows or Page keys step 1 dB. Home and End select bounds. Clamp keyboard increments and round them to four decimals. Double-click anywhere on the slider restores 0. Double-click the value opens precise numeric text. Enter or blur accepts a complete finite number clamped to the UI range, Escape cancels and IME composition stays local. Reject malformed text including trailing junk. Reject out-of-range values at the public model boundary.

4. Faders remain authorable while the mixer is bypassed. Protect an automation-owned parameter from a manual write, with an explicit disabled reason. Electron can store a separate fallback. GPUI defers that behavior until the automation editor can identify the audible owner. Preserve parameter IDs, bindings and curves.

## Risks / Trade-offs

A minimum fader is finite attenuation. Verify −12 dB against unity with signal ratio 10^(−12/20) and sufficient sample precision. Test an actual mute gate independently. Distinguish the saved value from the rounded readout.

## Constitution and license review

Checked the ownership, parity, lifecycle and provenance rules before research and after design. Original GPL-3.0-or-later work in the existing Rust and GPUI scopes. Use the in-tree MIT TypeScript data package and GPL-3.0-or-later Electron renderer as behavioral references. Preserve existing licensing and notices. No new dependency, copied asset, XML migration or distribution change is planned.
