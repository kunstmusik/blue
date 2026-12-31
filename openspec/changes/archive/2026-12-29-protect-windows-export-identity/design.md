## Context

The desktop already compares Unix device and inode. On Windows a canonical path can resolve to a replacement directory, and a worker's XML comparison precedes the final metadata check.

## Decisions

Use blue-host's existing Windows volume and 128-bit file ID reader. The portable metadata API on the pinned host toolchain lacks these stable IDs. The desktop same-file helper does not provide the adapter's no-follow open and reparse checks. Keep the handle open for the lifetime of the destination or instrument stamp so the ID cannot be recycled. Read attributes with read, write and delete sharing. Use directory backup semantics and reject reparse entries at the opened leaf. Reject unavailable IDs or access failures.

Preserve canonical directory checks, worker XML checks, cancellation and the existing immediate pre-publication recheck. Continue using sibling staging and no-clobber for new files. Compare pinned metadata without moving XML reads onto the UI thread. Managed Track cleanup retains its original handle through identity-checked deletion. If another reader prevents deletion, leave the file in place. Test a retry explicitly after closing the reader.

For CSD and instrument exports, retain the sibling file through `atomic_file::OwnedStage`. It checks identity before both publication and cleanup. A moved stage is left at its new location. For instrument replacement, release the destination stamp after its final comparison so our own open handle cannot block Windows publication. Use tempfile's MoveFileEx path to respect competing readers. Keep the locked project save's separate rename fallback unchanged. Audio staging already disables automatic TempPath cleanup and checks the private directory and captured file before removal.

## Risks and limits

These checks detect replacements observed through the final check. Path-based rename and cleanup still have a race after each check. Stage identity does not detect writes into the same file. In-place edits restoring metadata after XML verification can also escape detection. Do not expand the scope to unrelated file operations or infer filesystem guarantees beyond the test volume. Keep existing Linux and macOS checks and exercise Windows replacements and sharing violations in disposable CI fixtures.

## UI scope

No visible change. Existing conflict and I/O reporting handles the additional refusals without new controls or layouts.

## Constitution and license review

Original GPL-3.0-or-later Rust changes reuse the same Blue-owned Windows binding. No new runtime, build, helper, Node.js or packaging dependencies, assets, notices or inventory changes. The portable model, engine lifetime, script permissions and project history are unchanged.
