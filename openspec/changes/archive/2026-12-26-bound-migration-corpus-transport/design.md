## Scope and ownership

The Node test harness in rust/parity/corpus.mjs owns each short-lived native example process. It supplies one UTF-8 project or a JSON batch for the replacement probe. Preserve byte order, the single process per request, the 64 MiB report limit, all output comparisons, XML digests and atomic checks. Do not execute projects, save inputs on disk, use a shell or allow an unsuccessful invocation to count as a diagnostic match. Respect the existing script and media opt-ins.

Use the asynchronous Node child process and stream APIs already available to the test runner. Finish writing and close input, drain both output streams, and require a successful child exit. Handle write errors, exit failures, excessive output and a stalled reader with one bounded failure that does not repeat the request or dump project text. The caller still parses and validates the complete report. Check process completion before continuing. Use deterministic tests for long Unicode payloads and failures. Run the full real corpus on the pinned Node major and repeat the scan with a second locally available version.

No change to application loading, history, rendering, interactive behavior or the Rust/WASM boundary. The macOS samples show where the two processes waited. They do not establish a specific upstream defect or a frequency on other systems.

## UI scope

No visible change. Only the migration verification process is affected.

## Constitution and license review

Original GPL-3.0-or-later repository test code. No third-party code, data or assets are imported. No dependency, runtime, build, packaging, notices or licensing inventory changes. This remains an existing development test using local Node built-ins. There is no new Node requirement, launch site in the product or helper responsibility. Native product services are unchanged.
