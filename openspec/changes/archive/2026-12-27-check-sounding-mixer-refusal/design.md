## Context

Electron `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` lines 2630–2654 exercises a failed insertion around retained processors. The scripted Rust host cannot establish how Csound behaved. An engine slot number alone cannot distinguish a compile failure from a control collision, initialization failure or draining position.

## Goals and limits

Check controlled native failures after adoption. Keep compile and initialization evidence distinct, verify retained sound and a valid later placement. Do not claim generic editor recovery, support for arbitrary effect bodies in Rust or physical playback.

## Decisions

Use the existing native live Mixer test with its controlled fixture, silent Csound output and applied revision fences. The performance owns the current processors and revision. Preparation owns the candidate until publication or refusal. Check no partial adoption, unchanged owners and recovery using a fresh request. Use only deterministic fixture bodies. Keep compiler accounting distinct from active capacity. Retain Master last. Roll back by reverting the focused test.

## Verification and risks

Build the Release native test target, run the affected case repeatedly and run related Mixer tests. Check unchanged signal across rejection rather than inferring sound from the final status. Report any gaps in diagnostic provenance or physical hardware testing.

## Constitution and license review

Original test code in the MIT Blue Engine scope. No change to the Csound SDK relationship, existing third-party notices, linked dependencies, Node boundaries, packaging, desktop presentation or OS services.

## UI scope

No visible change. The test fixture exercises the Mixer below the desktop without altering controls, presentation or user-facing diagnostics.
