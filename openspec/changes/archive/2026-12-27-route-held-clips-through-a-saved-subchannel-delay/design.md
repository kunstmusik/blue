## Context

A live routing gesture should keep an already sounding Clip and its saved delay in the same run. Compare Electron’s `packages/blue-app/src/main/live-routing-parity.integration.test.ts` and the existing manual Send and retained delay cases.

## Goals / Non-Goals

Existing desktop and shared Mixer controls. Keep arbitrary processing, expanded startup modes and physical platform checks distinct.

## Decisions

Request only the verified startup profile. Require the same acknowledgements as the data and host layers and retain manual fallback before publication. Use typed Mixer edits and a held Clip with a Score join. Keep bypass and history working and avoid a second performer.

## Risks / Trade-offs

Never retry an ambiguous launch. A receipt for the previous owner may not authorize a new writer. Check that ineligible effects retain their previous compiled controls and a deferred edit is not reported as sounding.

## UI scope

No visible change. Use existing controls. Distinguish typed setup, silent output and real gestures.

## Constitution and license review

Original Rust work in the existing GPL-3.0-or-later scope. Electron supplies a behavior reference. Preserve typed history and the engine boundary. No change to XML, dependencies, notices, bundled assets, platform APIs or Node use. No new permissions or device access.
