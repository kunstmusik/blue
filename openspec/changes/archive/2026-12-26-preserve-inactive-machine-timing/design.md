## Scope and ownership

The TypeScript extension Machine has no Java counterpart in Blue 3ca3f405. Java Sound.java exposes fixed timing through no-op setters and ObjectBuilder.java uses editable timing. Electron's sound.ts reads historical Sound basic fields, machine.ts converts Sound to an Audio Machine, and machine-xml.ts persists the authored timing independently of the output. Its inactive sentinel and repeat are covered in machine.test.ts. Match setOutputMode by resetting a retained sentinel to Scale only when activating Score or Both. Keep regular editable modes intact.

The portable resource loader shared by project, standalone and library entries validates the exact owner, mode and timing. A legacy Sound cannot supply outputMode. Machine requires it and all other fields. Keep active direct sentinels rejected. The reference loader can set timing after setting output, which bypasses the editor normalization. Do not guess a score transform. Reject malformed XML atomically, with no partial replacement. No new XML extensions.

The typed Machine configuration operation validates before publication. Store previous timing with the configuration and swap both for rollback and undo. Preserve the repeat point, object key and existing replay authority. Retain the same history label, revision and no-op policy. Audio rendering continues to skip the retained generator. Test native, WASM and maintained TypeScript round trips and both successful and failed transitions. Cover standalone input and legacy conversion. Route inactive Audio Machine pattern rows through the same existing private occurrence path as ordinary Audio rows. Keep active modes and Repeat restrictions unchanged. Compare live TypeScript on a single step to avoid the existing recurring comparison’s use of a rewritten Both fixture. No callbacks, asynchronous workers or host lifecycle changes.

## UI scope

No visible change. This is a data acceptance and history change. It adds no control, presentation rule or interaction. Existing Machine configuration and Score Properties consume the same projections. The explicit sentinel uses the retained timing status documented in Phase 225b.

## Constitution and license review

Original GPL-3.0-or-later Rust and repository parity work. The Java and maintained MIT TypeScript implementations supply behavioral comparisons. No copied code, project attachments, third-party material, notice or inventory changes. No new runtime, build or packaging dependency, Node launch, helper responsibility, native service, execution grant or distribution change.
