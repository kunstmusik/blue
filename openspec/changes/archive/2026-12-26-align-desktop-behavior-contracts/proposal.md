## Why

Some older desktop requirements still call OSC local-only and treat the read-only MCP summary as the entire service. Editor, audition and output requirements also need precise boundaries before migration readiness can be assessed.

## What Changes

- Align the OSC binding, routing and bounded packet contract with the host and distinguish MCP summary access from permitted project actions.
- Describe UDO overloads and audition gates, the narrow Score Follow scenario, document titles and Freeze.
- Record the remaining Csound warning and color decisions and evidence, without changing historical specifications.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Desktop behavior and confirmation boundaries.

- `host-execution` — Document the OSC wire contract and bounds.

## Impact

This reconciles current desktop and host behavior in OpenSpec, retains the numbered historical Spec Kit specifications and grants no new execution or network access.
