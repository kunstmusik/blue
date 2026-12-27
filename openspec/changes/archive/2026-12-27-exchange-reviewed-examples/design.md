## Decisions

Read the Electron copies of mixer.blue and blueLiveMidi.blue as bytes. Check both digests independently of the host-free generation manifest before either enters the live reference. Work on disposable in-memory copies. These examples use GenericScore placements with GenericInstrument or BlueSynthBuilder. Treat saved command lines as inert project data. Do not run Csound, project scripts or external commands.

The first live TypeScript save establishes canonical XML including identities allocated during migration. Keep that exact baseline through the exchange. Change the level field in the second placement through the TypeScript model, then use the existing native and WASM document edits to shift the first placement's score event. Preserve the title. Compare complete saves and repeat both generation profiles before and after the Rust edit, including reload. Check the actual returned save with the TypeScript reader and generator. Reverse only the two score edits there and require the initial canonical XML byte for byte. This checks unrelated content without masking identifiers or rounding numeric data.

Use the existing project suite so filtered and full comparisons share the same commands and undo/redo assertions. A mismatch fails the named comparison. Keep desktop, engine, audio and unreviewed projects unverified by this check. Reverting this change removes only harness coverage.

## UI scope

No visible change. This exercises the portable data exchange boundary without desktop controls or file pickers.

## Constitution and license review

Original GPL-3.0-or-later test code under rust/parity. At de5696b25, read Steven Yi's packages/blue-app/assets/examples/features/{mixer,blueLiveMidi}.blue in place under the examples notices and existing GPL grants in LICENSING.md. No redistributed examples, copied implementation, notice changes, new runtime, build or packaging dependencies, Node requirements, helper responsibilities or platform services. Preserve document ownership, execution isolation, existing live TypeScript comparisons and the independent original generation regression checks.
