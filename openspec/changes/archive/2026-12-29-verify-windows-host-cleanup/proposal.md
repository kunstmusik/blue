## Why

The Windows host job selects library tests. Cargo therefore never runs the existing integration test for an External generator whose PowerShell parent exits while a descendant keeps its pipes open. This leaves a specific check in the platform inventory without a Windows runner.

## What Changes

- Run only the existing Windows descendant timeout case in the host matrix.
- Require its exact passing result and protect the step in workflow tests. Repeat the corresponding Unix checks separately.

## Capabilities

No product contract changes. This is CI coverage for existing host behavior.

## Impact

The Windows runner links one Rust integration test and uses the test's fixed disposable inputs. Project command permissions and packaging stay unchanged.
