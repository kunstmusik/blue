## Scope and ownership

In the [Windows study](../../../specs/rust-development/evidence.md#phase-407-desktop-integration-candidate) both click paths sometimes observed the end before dispatch. Change only the empty-read wait on the GPUI offline child's stdout. Process retains the same cancellation flag, joins and bounded drain. The reader checks cancellation before every read and still checks pipe availability before consuming bytes. Keep progress parsing, diagnostic streams, meter output, worker cancellation, sentinel, destination publication and retry unchanged.

Use a 500 microsecond standard library sleep on Windows. It costs more wakeups on a quiet pipe and cannot be unparked early. Scheduler delays can exceed the request. A blocking read alone risks hanging when a descendant keeps a writer open. Retaining a writer to signal shutdown would also suppress EOF. Reusing the existing adapter avoids new handle ownership, OS bindings or async runtimes. macOS and Linux keep the interruptible Unix stream with a timeout.

## Verification

Exercise EOF and cancellation with silent and buffered writers. Repeat the original five opt-in series. Keep all three warmups and 20 measured pairs per series. Separate end reports at click entry from those arriving during dispatch. Retain failures even when sentinel and PCM checks pass. A report measures observed position and cannot determine the last synthesized frame.

## UI scope

No visible change. The control, gesture and result messages stay intact. This is a GPUI process scheduling correction, with no corresponding Electron control change.

## Constitution and license review

Original GPL-3.0-or-later Rust and tests in apps/blue. No new runtime, build or packaging dependencies, Node helpers, foreign callbacks, assets or notices. Project grants, private playback server, standalone execution and CSD generation are unchanged.
