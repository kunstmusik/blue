## ADDED Requirements

### Requirement: Desktop Node dependency boundary

Rust and GPUI designs MUST disclose new runtime, build and packaging dependencies or state that there are none. New desktop features MUST use native services without adding Node.js requirements, TypeScript helpers or production imports from Electron packages. The current helper MUST stay limited to its existing Unified Libraries and Blue Share operations. Any exception requires prior project-owner approval and a documented scope, rationale and removal plan.

#### Scenario: Reuse of the library helper

- **WHEN** a feature proposes a new service behind the existing library process
- **THEN** the reviewer treats it as a new dependency even with no new executable and requires a native implementation or an approved exception

#### Scenario: Existing compatibility paths

- **WHEN** a change fixes an existing library operation or adds cases to the live TypeScript, Node WASM or browser comparison suites
- **THEN** it can use the existing tools without an exception if it adds no Node requirement or helper responsibility

#### Scenario: Indirect packaging dependency

- **WHEN** a proposed desktop build step requires Node to generate a shipped asset
- **THEN** the design records the new Node requirement and explicit project-owner approval before implementation, even if the installed application never launches Node
