## Why

Development builds currently compile opt-in engine fixtures and timing probes alongside ordinary correctness cases.

## What Changes

Compare a disposable desktop build with live-engine-tests and performance-tests features against the same test binary without gates. Preserve explicit runtime opt-in and hardware guards.

## Capabilities

No change to published requirements. Apply the Rust development verification contract.

## Impact

Compare enabled and ignored discovery by name, measure relinking after an edit, and lint all retained combinations. Require documented commands and CI compilation before adopting any gate.
