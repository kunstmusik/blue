## Context

The GPUI transport maps marker navigation and rewind to shared Score seek. The existing engine contract leaves independent Clips running. Electron's shared playback in packages/blue-app/src/main/shared-project-playback.ts is the behavioral reference.

## Decisions

Use a controlled 120 BPM project and real null capture. Join the Score and seek in both directions while a continuous private gain is installed. At each receipt compare signed samples on both sides of the crossing against the expected curve on the new project beat. Track the voice, owner, session and Clip phase independently. Pick destinations at which the old clock differs from the target.

## Risks and verification

A late check can miss one stale block. Include the crossing block itself. A retrigger can hide behind periodic audio, so separate transport and voice observations from signal measurements. Keep this test independent of ordinary Score restarts and general writer handback. Any proven correction must preserve the existing loop and pause tests. Roll back independently if a change compromises those cases.

## UI scope

No visible change. These checks use the existing host commands.

## Constitution and license review

Original Rust and existing controlled fixtures within current scopes. No dependencies, device use or execution grants added.
