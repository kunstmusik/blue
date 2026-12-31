# Proposal

## Why

The last two bundled projects whose first generation error concerns portable score behavior are two title variants of the legacy pvoc2 example. Both need private instruments with automation and local opcodes. A static substitution would lose their time-varying synthesis controls.

## What Changes

- Support render-local Audio Machine parameters, automation curves and local opcodes for ordinary timeline playback and export. Cover migrated Sound and current Machine placements.
- Compare disk CSD, realtime CSD and playback data on native Rust, Node WASM and Chromium WASM. Render trusted synthetic material offline.
- Retain explicit diagnostics for placements that need unsupported control timing or auxiliary resources. Do not run example scripts, resolve external commands or change XML ownership.

## Capabilities

### Modified Capabilities

- `csd-generation` covers private audio voices, parameter envelopes, opcode allocation and playback metadata.

## Impact

Extend only portable Rust, its validation tools and OpenSpec evidence. Reuse existing TypeScript behavior within the GPL-3.0-or-later Rust scope with the Blue data MIT notice. Use Java for behavioral evidence. No new dependency, copied Java code, binary, example or host permission is needed.
