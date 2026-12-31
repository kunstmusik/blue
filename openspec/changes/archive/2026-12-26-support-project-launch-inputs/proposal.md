## Why

Composers opening several local files from a terminal currently get a usage error. Java users also need an equivalent way to generate a CSD without starting the workbench.

## What Changes

- Accept multiple launch files and local file URIs, resolving relative paths in the caller's directory and diagnosing failed files independently.
- Support headless disk CSD compilation with Java's long and short options, scoped permissions and no replacement of existing output.

## Capabilities

### Modified Capabilities

- `desktop-workbench` gains batch startup and single-project command-line CSD generation.

## Impact

Only desktop startup, tests and command-line behavior change. Existing project files and ungranted opening remain unchanged.
