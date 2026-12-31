## Context

See packages/blue-app/src/main/live-mixer-playback.integration.test.ts at the private filter definition and final retirement case. The unprefixed name calls a local Classic opcode. The dollar-prefixed name is a numeric macro. The existing stock constant uses the same startup source checks.

## Decisions

Use one shared numeric source witness. Require one validated, standalone positive decimal definition at startup. Bind it to both compiled orchestras, unchanged Global Orchestra text, eligible source owners and the original clock. Require a sole enabled or bypassed Master Post private Classic filter on an ordinary empty-start, unpanned stereo Score pass. Both gain sites must refer to exactly that opcode name as a macro. Emit only a fixed private program with validated numeric fields. Never forward arbitrary identifiers, preprocessor bodies or expressions into the live compiler. Keep the unscaled and stock pi paths independent. Preserve Subchannel ordering and Master last.

## Risks and verification

Cover same-name references, unrelated names, missing or changed dependencies, invalid expressions, duplication, placement and stale proposals. Check project save and reload, the existing history path and both captured channels through installation, removal and restoration. Compare the authored CSD against TypeScript separately from the live lowering. Refuse unsupported initialization and control families. Roll back just the new program.

## Review outcome

Scaled filters remain eligible for insertion and restoration. Replacing their cutoff on the same live owner would overlap two gains on the unchanged right channel. Keep that edit pending until Play. Reserve the M_ namespace and reject names occurring as substrings elsewhere in the compiled orchestra. Undo of a Global Orchestra edit rechecks the confirmed Mixer without clearing unrelated replay warnings.

## UI scope

No visible change. Processor qualification and audio generation use the existing effect controls and diagnostics.

## Constitution and license review

Original Rust and test code in existing scopes using the existing fixture. No additional third-party sources, dependencies, platforms, runtime services, Node authority or packaging change.
