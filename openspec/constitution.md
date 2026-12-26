<!-- Sync Impact Report
7.0.0 to 7.1.0, 2026-12-25. Expand the GPUI review rules so new work
has consistent design targets even when Electron's rendering varies.
Synchronize the design and typography guides, contributor guidance and
OpenSpec requirements. Preserve matched comparisons and release defaults.
-->

<!-- Sync Impact Report
6.1.0 to 7.0.0, 2026-12-20. The owner approved replacing Principle IV’s
blanket desktop JavaScript prohibition so trusted projects can use scripted
music and the console. Require an independent grant, bounded native VM
and cancellation. No Node or external commands. Synchronized the OpenSpec
configuration, host contract, contributor guidance and playback documentation.
-->

<!-- Sync Impact Report
6.0.0 to 6.1.0, 2026-12-20. Principle IV now covers qualified ordinary
server playback so GPUI can perform authored automation and report progress,
completion and Mixer readings from the same committed snapshot. The expanded
runtime guidance keeps Blue Engine in a separate process. Synchronized the
OpenSpec configuration, root, Rust and GPUI guidance, and playback docs.
-->

<!-- Sync Impact Report
5.0.0 to 6.0.0, 2026-12-18. Principles II and V now prioritize Electron
for Rust parity because the port must reflect the current desktop experience
where it differs from Java Blue. GPUI verification requires matched screenshots.
Updated root and GPUI agent guidance and OpenSpec configuration. Java historical
evidence, serialization contracts and release defaults remain in force.
-->

<!-- Sync Impact Report
4.2.0 to 5.0.0, 2026-12-17. The owner authorized Rust-first development
and Electron maintenance on this branch. The previous workflow required
a second set of feature documents and assumed Electron was the only host.
OpenSpec replaces the old templates and commands. Updated project and scoped
AGENTS.md, configuration, skills, contributor guides and verification together.
Existing Java compatibility, XML acceptance, licensing, history, performance
and release obligations continue. Prior amendments are in Git history.
-->

# Blue engineering constitution

New development targets the Rust libraries and GPUI desktop app. Maintain
the shipped Electron application, TypeScript reference and existing release
paths. Switching defaults requires a separate reviewed change.

## Core Principles

### I. Portable Data Core and Strict Boundaries

`rust/crates/blue-data` MUST share one host-independent model across native Rust and
WebAssembly. It MUST leave filesystem access, process control, execution of external
languages, device access and UI to hosts. Bindings MUST expose the same document
operations and diagnostics. Execution capabilities require explicit opt-in.

In the TypeScript implementation, `@blue/data` MUST contain platform-neutral Blue data models and business logic with no UI,
Node.js built-in, or DOM-only runtime dependency. It MUST use top-level static ES imports;
`require()`, dynamic `import()`, and inline `import("...").Type` annotations are prohibited.
File access, subprocesses, Electron APIs, and presentation logic MUST remain in host packages.
The same data APIs MUST behave consistently in browser and Node.js hosts. This boundary keeps
project logic reusable, bundle-safe, and independently testable.

### II. Java-Compatible Behavior and Explicit Serialization Contracts

For the Rust port, the current Electron application and its TypeScript packages take precedence
over Java Blue for behavior and appearance. Java Blue remains a required reference for historical
formats, migrations and legacy project semantics. `.blue` XML MUST remain the canonical project
format. Each implementation MUST load supported Java Blue projects and independently serialized
resources through explicit contracts for expected elements, attributes, values, and historical
forms. Supported data MUST survive load/save, copy, and applicable history operations. Java Blue
is not required to load or preserve Blue 3 extensions.

Loaders MUST load and validate expected data, migrate documented historical forms, and report
unexpected elements, attributes, types, or values with a warning or error. Unexpected input MUST
be rejected unless a documented compatibility rule permits a warning. A warning may permit
ordinary editing and saving only when that rule establishes that ignoring the input cannot
change supported content or provides an explicit supported retention contract. Potentially
meaningful discarded data MUST NOT be followed by ordinary activation, import, or saving.
Malformed values in known fields MUST have a separately defined rejection or recovery rule;
missing historical fields MAY use documented defaults. Java loaders' incidental tolerance of
unknown input does not establish a supported compatibility form.

Supported fields MUST have an authoritative model representation. Generic unknown-XML bags MUST
NOT substitute for identifying supported fields or diagnosing unexpected input. A named deferred
or extension payload MAY retain serialized data when its accepted shape, owner, validation,
copy/save behavior, and execution limitations are explicitly specified. An unavailable runtime
does not make otherwise supported serialized data unexpected. New Blue 3 fields MUST
use the simplest representation meeting the feature contract; separate raw-value or presence
state requires an explicit compatibility need.

Established byte-level fixtures MUST continue to match where exact output is part of the
contract. Structural project migrations MUST run on raw XML before model deserialization;
class-local compatibility MUST also work for standalone resources. Any intentional divergence
from the applicable reference behavior MUST be named in the feature spec and plan, justified, and covered by
deterministic validation.

### III. Canonical State Ownership and Explicit Contracts

Every durable or runtime state domain MUST have one documented canonical owner. In Rust the
document owns the project. Each editable GPUI session owns its document, history and
savepoint. The WASM boundary exposes detached views and typed operations.
In Electron the main process owns the active `BlueData` project document; renderers consume serializable snapshots and
submit explicit typed patch intents. Renderer session state, caches, derived artifacts, and
app-wide settings MUST NOT enter `.blue` XML unless the project model explicitly defines them.
IPC, preload, engine, and Java-runtime boundaries MUST use typed, serializable, validated
contracts with explicit failure behavior. This prevents split-brain state and accidental changes
to project persistence.

Every user-visible action that changes active `BlueData` project content MUST participate in the
canonical `ProjectHistory` commit path, either through typed document patches or an approved direct
structural mutation adapter. Each action MUST have a semantic history label and support undo and
redo without losing identities, ordering, references, dirty-state accuracy, canonical publication,
or required runtime reconciliation. New or modified project writers MUST include focused
commit→undo→redo coverage at the lowest practical boundary. Transient previews, selection, hover,
playback telemetry, caches, and other disposable session state are not history entries; however, a
preview that results in a durable project edit MUST commit its final value through project history
and MUST restore canonical document/runtime state when cancelled. A deliberately non-undoable
project mutation requires an explicit rationale and project-owner approval in the feature spec and
plan.

### IV. Host-Owned External Runtimes and Engine Isolation

The GPUI host MUST own playback, temporary files and cleanup. Project Play MUST
prepare the ordinary Score, initial controls, authored automation, playback clock
and requested meter bindings from one committed snapshot in one cancellable compile
session. Java, JavaScript and local audio grants MUST remain explicit, independent
and scoped to the project. Desktop JavaScript MUST run only for a trusted project
with its own grant, in an isolated native VM without a module loader, host services
or Node. Bound time, input, output, heap and stack, support cancellation and retire
stale sessions. This grants no external command access. Native and JS execution
adapters own their per-compile sessions, capability checks and cancellation.

For supported project playback, the GPUI host MUST launch and verify ownership
of a private, separate Blue Engine server through the native host adapter. It MUST
negotiate required capabilities and finish qualified startup before performing.
Progress, completion and meter observations MUST belong to the active run and pass.
Stop, close, failure and supersession MUST invalidate outstanding results and retire
owned resources. Repeating MUST require a verified natural completion with positive
progress and zero Csound errors.

Explicit standalone CSD playback MUST use the separate Blue Engine's
`--run-csound` service. A project MAY fall back to that service after a known
capability mismatch only when it can preserve the requested sound, automation,
transport and observations. Incompatible or failed playback MUST produce a
recoverable diagnostic. Engine lifetime MUST remain independent of project
persistence and disk generation.

`@blue/data` MAY define abstract execution contracts but MUST NOT launch Java, access files, or
connect directly to the audio engine. Electron main owns Java helper lifecycle, filesystem and
process access, ZeroMQ transport, and host capability detection. Electron engine communication MUST
flow through the versioned `@blue/engine-client` protocol; renderer and data code MUST NOT couple
to engine-native state. Known, supported Clojure, Jython, and other host-backed project metadata
MUST round-trip when their runtime is unavailable. Serialized-data acceptance MUST be evaluated
separately from runtime availability; unavailable execution MUST produce a clear, recoverable
diagnostic without corrupting the project.

### V. Evidence-Driven Parity and Regression Safety

Behavior, serialization, rendering, runtime, and UI changes MUST include verification proportional
to their risk. Parity fixes MUST begin with the applicable source and evidence below.
Behavioral fixes MUST add or update a focused automated regression test at the lowest practical
boundary; bug fixes MUST reproduce the failure first when the harness supports it. Serialization
changes MUST cover current and historical accepted data, canonical round trips, Java-compatible
XML, unexpected and invalid input diagnostics, and atomic load/import failure. Supported retained
payloads MUST have focused ownership and copy/save coverage. Changes affecting project content
MUST cover applicable history restoration as required by Principle III.
Runtime and IPC changes MUST cover success and failure contracts. If automation is impractical,
the design MUST record why and the change MUST provide deterministic manual validation. A change
is not complete until affected tests, type checks, lint, and builds pass or a scoped exception is
documented. Correctness and speed evidence MUST follow the separate validation policy below.

### VI. License Boundaries and Source Provenance

Before coding, agents MUST consult `LICENSING.md` and the affected component's license files,
package metadata, third-party notices, and file-specific headers. `LICENSING.md` is the repository's
license-scope map; component and third-party terms MUST be checked rather than inferred from the
repository default or a package's license field. Copying, adapting, translating, or moving code
across scopes, including Java parity work, MUST be checked for compatibility with the destination
and intended distribution. New or changed dependencies, bundled assets, examples, generated tables,
and snippets MUST receive the same check. This protects the repository's existing license boundaries.

Incorporated third-party material MUST have documented provenance: source URL and revision/version
when available, applicable license, destination scope, and required attribution, notices, license
texts, or source distribution. Existing notices MUST be preserved, and affected inventories and
packaging checks MUST be updated. Public availability MUST NOT be treated as permission to reuse
source code. Original implementations from public behavioral or mathematical descriptions MUST cite
their references; translations and AI-generated adaptations MUST NOT be used to bypass the terms
of incorporated material.

Unresolved permission or compatibility MUST block incorporation of the affected material, while
unaffected work MAY continue. Use a compatible alternative or resolve the issue with the project
owner before incorporation. Project-owner approval or a constitutional exception MUST NOT be
treated as granting third-party rights or waiving license obligations.

## Additional Constraints

### TypeScript and Import Discipline

Production TypeScript MUST compile in strict mode and use explicit, statically analyzable module
boundaries. New abstractions MUST solve a demonstrated need; changes MUST prefer the simplest
design that preserves existing contracts. Package dependency direction MUST keep `@blue/data`
independent of Electron, React, Node.js, and host runtime implementations.

### XML and Serialized Resources

TypeScript XML parsing MUST use `@rgrove/parse-xml` through the
repository's `Element`/`Elements` utilities.
The Rust `rust/crates/blue-data` library MUST use one host-independent Rust XML reader
for both native and WebAssembly targets. It MUST enforce the same acceptance and migration
rules below, reject unsupported content before publication and verify supported XML against
`@blue/data` on native Rust, Node WASM and browser WASM. This does not authorize replacing
the TypeScript parser or activating partially supported projects in the application.
Callers own file I/O through APIs such as `BlueData.loadFromString(xml)` and
`blueData.saveToString()`. The acceptance policy applies to projects, standalone instruments,
effects, SoundObjects, UDOs, and their supported library or BlueShare payloads. Each serialized
root and owning class MUST define its expected members, historical aliases/forms, cardinality,
value validation, defaults, and warning/error rules. Declared maps or extension points MUST
specify their allowed contents; they are not blanket permission for arbitrary XML.

Unexpected-input diagnostics MUST identify the source/resource context, owning element path,
offending member or value, severity, and recovery behavior. Validation MUST inspect relevant input
before parsing or loading discards information needed to detect violations. Failed loads/imports
MUST leave the active document, destination library, and source files unchanged. Known text/code
content MUST retain significant whitespace. Serialization output and retained payloads MUST NOT
expose mutable aliases into canonical model or history state.

New persistence locations MUST be named in the spec and plan, including their owner, lifetime,
migration behavior, and relationship to `.blue` project data.

### Migration Ownership and Historical Evidence

Changes spanning project sections or restructuring the project graph MUST use project migrators
on raw XML before model deserialization and canonical-form validation. Historical aliases,
value encodings, defaults, or subtree changes confined to a reusable class MUST be handled at
that class's loading boundary or by a shared resource migration reached by every applicable
loader. Standalone instrument/effect/library/BlueShare loading MUST NOT depend on first loading
a `BlueData` project or on a project version that the resource does not carry.

Every migration MUST have one documented owner and scope, defined ordering and preconditions,
and deterministic behavior for conflicting current/historical forms. Reapplying normalization
to canonical data MUST NOT duplicate or alter supported content. Composed project and class
migrations MUST be validated together, including independently serialized roots where applicable.

Compatibility research MUST examine relevant Java loader and writer history, project upgraders,
standalone disk/library/BlueShare entry points, and available historical artifacts. Record source
revisions, the evidence for accepted historical forms, and the canonical output. A historical typo
or permissive loader branch MUST NOT become an accepted form without evidence or an explicit
compatibility decision. Research and fixture provenance remain subject to Principle VI.

### State and Persistence Boundaries

Project XML, app-wide program settings, library databases, renderer session state, and generated
audio/CSD artifacts are distinct stores. A feature MUST identify which store it reads or mutates
and MUST define recovery for migrations or partial failure. Derived state MUST remain disposable;
project mutations MUST flow through the canonical project document bridge.

### Host-Path Portability and Boundary Forms

Host filesystem paths MUST remain in native OS form when passed to `fs`, `path`, `os`, or process
APIs. Values used for identity or de-duplication, and values serialized, embedded, or sent through
external text protocols, MUST be explicitly converted at a named boundary. Native paths, canonical
host identities, and external path text MUST NOT be compared interchangeably. Canonical identity
rules MUST be implemented by a reusable platform-aware helper rather than ad hoc conversion at
call sites. Path-sensitive tests MUST use `path`/`os` builders, synthetic Windows fixtures, and
injected OS errors or native runners for non-portable permissions and symlink behavior; POSIX
`chmod` behavior MUST NOT be assumed on Windows. Cross-platform host-path changes MUST be validated
on the supported Windows CI target.

## Development Workflow

### Parity References

Rust parity work MUST start with the relevant Electron or TypeScript source. Use the live
TypeScript implementation for differential checks. Where Electron lacks the behavior, consult
Java Blue and document the basis for the chosen behavior.

For new and changed desktop UI the [Rust/GPUI design standard](../DESIGN.md#gpui-ports)
and [typography guide](../docs/typography.md) are canonical. Changes MUST preserve
authored presentation data and apply semantic roles, accessible states and shared
layout and input geometry to application controls. Electron remains the visual
reference. Resolve conflicting visual details in favor of the standard and
record the difference. Rule changes MUST update the guides in the same review.

For GPUI ports, inspect Electron components, styles, theme definitions and rendered screenshots
before implementation. Before delivery, compare screenshots of both running apps at matched
viewport width, display scale, zoom, theme, project and interaction state. Verify layout,
spacing, typography, colors, icons and control styling. Record the reference revision, capture
conditions, comparison evidence and specific reasons for each intentional difference.
Missing visual evidence MUST be reported as an open verification gap.

For Java compatibility work and for behavior mismatches, rendering failures, XML compatibility
or formatting defects in TypeScript, consult the Java implementation before editing. Primary references are
`~/work/nbprojects/blue/blue-core` and `~/work/nbprojects/blue/blue-ui-core`; when applicable,
compare Java-generated artifacts such as `~/work/blue/demo2026/01.csd`. Serialization work MUST
also consult relevant Java Git history and distinguish class-local compatibility from project
structural migrations and standalone resource entry points. Divergence from Java is permitted
only when intentional and documented.

### Spec-Driven Delivery

Material features MUST use OpenSpec. Keep current behavior in `openspec/specs/<capability>/`
and proposals, requirement deltas, designs and tasks in `openspec/changes/<change>/`.
The design serves as the implementation plan. Review the principles before research and
again after design, including license scopes, source provenance, distribution obligations
and unresolved issues. For original work within one scope, a short statement suffices.
Identify owners, boundaries, compatibility and runnable verification in the tasks.
Before archival, verify the implementation, reconcile the delta into current requirements
and retain reusable evidence alongside the affected capability. Leave pending work open.
Use the older `specs/` tree as historical evidence.

### Correctness and Performance Validation

New or modified tests MUST separate functional correctness from elapsed-time, frame-rate,
throughput, and comparative speed assertions. Ordinary CI MUST retain the same functional
workloads and assertions when speed measurements move to an opt-in suite. Deterministic
work/render counts, fake-clock scheduling tests, audio sample/output equivalence, and runtime
failure contracts remain correctness checks. Test timeouts prevent hangs; they do not establish
product performance acceptance. Oversized correctness cases SHOULD be split into independent
scenarios rather than moved out of ordinary CI merely because they time out.

Speed measurement suites MUST use explicit opt-in commands, separately from default correctness
commands. Hosted performance collection MUST NOT run automatically on PRs, pushes, or schedules.
Manually dispatched hosted-CI measurements MAY support cross-platform diagnosis. Performance
acceptance MUST use a documented, controlled desktop/reference-machine configuration and retain
the applicable product budgets. Ordinary CI success MUST NOT be reported as speed acceptance.

Specs and plans with performance criteria MUST name the measured boundary, representative
workload, reference configuration, sampling/warmup and comparison procedure, and retained raw
evidence. Record revisions and relevant hardware, OS, runtime, browser, device, and power/display
settings. Declare budgets and environment-health rules before observing results; retain failed
observations and distinguish pass, measured failure, inconclusive conditions, and collection or
functional errors. Successful collection alone MUST NOT establish acceptance, and retries or
discarded slow samples MUST NOT be used to manufacture a pass.

Legacy mixed suites not yet migrated MUST be inventoried with explicit follow-up work. Until
that work is verified, documentation MUST describe the implemented scope and remaining timing
coupling rather than claim that the whole workspace is separated. The current application
and data commands, inventory, and measurement boundaries are in `docs/performance-testing.md`.

### Change Discipline and Validation

Implementation MUST preserve unrelated work, keep edits surgical, and avoid speculative
infrastructure. Reviews MUST compare the result with the feature spec, plan, tasks, applicable
reference evidence, and this constitution. Validation MUST target affected packages first and expand
to repository-wide checks in proportion to cross-package risk.

## Governance

This constitution supersedes conflicting project plans, research notes, and runtime
guidance. Amendments require an explicit constitution update that states the rationale, applies a
semantic version bump, prepends a Sync Impact Report, and synchronizes affected configuration and
guidance in the same change.

Versioning follows these rules: MAJOR for removed or incompatibly redefined principles or
governance; MINOR for a new principle, section, or materially expanded mandatory guidance; PATCH
for non-semantic clarification or correction. The original ratification date never changes.

Every implementation plan MUST evaluate all core principles before research and after design.
Every task list MUST include the constitution-required compatibility, verification, and applicable
licensing work.
Code review MUST treat an unexplained MUST violation as blocking. A necessary exception MUST be
documented in the change design with the rejected compliant alternative and
MUST receive explicit project-owner approval.

**Version**: 7.1.0 | **Ratified**: 2026-04-11 | **Last Amended**: 2026-12-25
