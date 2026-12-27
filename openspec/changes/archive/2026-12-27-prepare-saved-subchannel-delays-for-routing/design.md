## Context

A composer reopening a Send into a Subchannel with a fixed stereo delay can adjust its level, but a live destination change needs a plan that retains the original delay owner. Compare Electron’s `packages/blue-app/src/main/live-routing-parity.integration.test.ts` and the existing manual Send and retained delay cases.

## Goals / Non-Goals

Portable model and CSD construction for an explicitly selected shared profile. Leave the existing manual and ordinary playback paths unchanged. Keep arbitrary effect code, automated racks and new resource access outside this change.

## Decisions

Use the existing warm processor and route protocol. Seed the real Subchannel site, with Master last. Verify the generated effect call and exact bus before using its UDO. Preserve the saved processor across changes to the feeding Send, including its move to Master. Avoid two writers and keep the stored manual amounts.

## Risks / Trade-offs

Do not transfer the compiled owner to a different effect with identical text. Validate rate, block size, eligible delay syntax, key, placement and source independence. Exercise stale plans, rejection and replay.

## UI scope

No visible change. Use existing controls. Distinguish typed setup, silent output and real gestures.

## Constitution and license review

Original Rust work in the existing GPL-3.0-or-later scope. Electron supplies a behavior reference. Preserve typed history and the engine boundary. No change to XML, dependencies, notices, bundled assets, platform APIs or Node use. No new permissions or device access.
