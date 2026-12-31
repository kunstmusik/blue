# Proposal

## Why

All bundled examples can be loaded, but fifteen documents first fail generation on score or voice behavior independent of external execution. Numeric event syntax, tracker grids and lines account for thirteen of these first diagnostics and overlap in some files. Musicians need these objects to participate in export and playback without a helper.

## What Changes

- Extend portable numeric event parsing with explicit carry, relative starts and bounded arithmetic. Retain strict diagnostics for malformed or unrepresentable input.
- Generate tracker notes and line control events, including render-local tables and instruments, for supported historical and canonical inputs.
- Check live TypeScript output on native and WASM, exercise trusted synthetic renders, and measure generation without external hosts. Leave private Machine automation, guests, media and external commands separate.

## Capabilities

### Modified Capabilities

- `csd-generation` covers portable score semantics, allocation, placement, failure and regression checks.

## Impact

The Rust model, its parity drivers and capability evidence change. Existing XML ownership, GPUI controls and runtime opt-in remain intact. Use the existing Blue data MIT attribution in the GPL-3.0-or-later Rust scope. No dependency, asset or Java code transfer is needed.
