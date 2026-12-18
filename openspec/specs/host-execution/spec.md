# Host Execution Specification

## Purpose

Compile trusted projects that require scripts or audio metadata while keeping the [portable model](../project-xml/spec.md) independent of runtimes. See [supported adapters and limits](evidence.md).

## Requirements

### Requirement: Explicit capabilities

The compiler SHALL request scripts and resources only through caller-supplied capabilities. Loading, copying and saving MUST never execute project code.

#### Scenario: Runtime absent

- **WHEN** a model contains a supported script with execution disabled
- **THEN** the script survives canonical reload and a compile requiring it reports a diagnostic without changing the document

#### Scenario: Restricted audio lookup

- **WHEN** a WAV reference resolves outside the native host's allowed root
- **THEN** the host rejects the request before returning metadata

### Requirement: Isolated compilation

Each compilation MUST start a fresh session, preserve on-load, score and instrument execution order and release resources on success and failure. WASM replay MUST reuse answers without repeating side effects and reject excess requests and reply bytes.

#### Scenario: Shared script state

- **WHEN** on-load initializes a counter consumed by score and instrument scripts
- **THEN** each stage observes the preceding writes and the next compilation starts from a fresh counter

### Requirement: Cancellation and supersession

The JS wrapper MUST invalidate active work on replacement attempts, committed edits, newer requests, abort and close. Late results MUST be discarded and acquired sessions disposed once.

#### Scenario: Session arrives after close

- **WHEN** an asynchronous session is acquired after the document closes
- **THEN** the session is released without invoking a closed handle or publishing a result
