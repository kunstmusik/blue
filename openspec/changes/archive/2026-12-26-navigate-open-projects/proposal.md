## Why

Opening the same file through a different path can put a second editor in competition with a dirty first window. Composers also need to load several pieces together and switch between projects without searching among detached panels.

## What Changes

- Resolve existing project owners for Open, Welcome, recent entries and drops. Provide an explicit second editor from disk.
- Support multi-selection with independent diagnostics and serial recovery questions.
- Add Previous Project and Next Project for the main project windows.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Change project file selection, recent and drop behavior and add project cycling.

## Impact

Desktop actions, native picker, recovery question sequencing and window focus. Existing disk conflict checks, runtime permissions, XML, history and release defaults remain in force.
