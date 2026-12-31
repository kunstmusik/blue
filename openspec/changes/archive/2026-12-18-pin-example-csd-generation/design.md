## Context

At `414821b75`, exchanging the outcomes of `blueLiveMidi.blue` and `automation1.blue` still passes both generation floors. The existing live TypeScript checks call `toCSD` and `toDiskCSD` from `packages/blue-data/src/blue-data.ts` on two reviewed Sound scores.

## Goals / Non-Goals

Catch individual regressions and changes in successful output. Keep XML acceptance, compatibility with TypeScript, runtime availability and audio verification separate.

## Decisions

- Reuse `visitExamples` to group identical bytes while retaining every path. Compare each source SHA-256, the SHA-256 of each complete UTF-8 CSD or the exact first missing-runtime diagnostic. Preserve title undo, unchanged XML and source checks. Check the result after canonical reload.
- Retain the separate SHA-pinned live comparison. The general scan uses only Node WASM, with no host, engine or script evaluation. Fail unexpected generation errors. Report mismatches by project and profile.
- Let maintainers print a candidate for review. Verification never updates the manifest. Require review for improvements as well as regressions.

## Risks / Trade-offs

Formatting changes affect hashes. Review affected output and live comparisons before accepting a new baseline. A matching hash establishes output stability. Musical correctness still needs independent evidence.

## Constitution and license review

The change adds original GPL-3.0-or-later verification code and metadata. No new dependencies or copied project or CSD content. The two example trees retain their individual notices. No API, release, Java or GPUI change.
