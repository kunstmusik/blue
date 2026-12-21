## Context

A missing Blue Engine or Csound installation is difficult to diagnose before a performance.

## Goals / Non-Goals

Report the configured Blue Engine and Csound availability from an explicit check without starting audio. Verify missing, failing and usable installations and keep non-engine tools available.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/settings/RealtimeRenderSettings.tsx at dd1944e88. Capture screenshots using the dark settings window at normal and constrained sizes, 100% and 120% zoom. Preserve draft, default, reset, apply and cancel patterns. Keep explicit native scans and the separate GPUI preferences profile.

## Decisions

Persist absolute Blue Engine and Csound library paths for managed playback. Explicit settings take precedence over the environment, then the local bundle and system defaults. Check the draft independently. Keep standalone CSD, file playback and disk rendering separate. Do not expose inactive executable settings or accept raw freeze flags.

## Risks / Trade-offs

Missing installation — When the selected executable or library cannot be used, the user sees a diagnostic identifying the missing prerequisite.

Successful check — When the configured installation reports compatible capabilities, settings display the outcome without opening an audio stream.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
