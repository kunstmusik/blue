## Context

Electron packages/blue-data/src/blue-data/csd-mixer-codegen.ts and packages/blue-data/src/mixer/live-mixer-plan.ts preserve ordered Pre and Post processing. Use Rust’s existing shared execution and routing contracts.

## Decisions

Use existing channel, Send and parameter identities. Track disabled entries separately from enabled Sends with zero level. Observe actual routing capacity and validate the full layout before adoption. Retain the existing destination and topology boundaries for this increment.

## Risks and verification

Save and reopen multiple Sends to the same destination. Inspect routing order, stable owners, independent controls and gates. Check audio with deterministic, guarded captures. Distinguish live update, bypass and restoration from replay and preserve existing negative cases that remain unsupported.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.
