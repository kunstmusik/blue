# Runtime data model

[Spec 134](spec.md) adds no persistent fields. BlueData, the existing library and ProjectHistory own authored relationships. The records below are derived per open document. The quoted rules are the validation constraints for their fields. Units and wire limits follow the [engine contract](contracts/engine.md).

## Session and request (all stories)

Main captures document identity and revision, the Project Audio owner, request sequence, cancellation epoch, dependency revisions and caller. The coordinator owns preparation and device retirement. A cold request binds the reserved generation before asynchronous work and the native session before submission. New document, device or Power-off invalidates outstanding work. Check again on every async continuation.

> Document, session, generation and request are required. Request IDs increase within a session and are never reused.

## Selection and sequenced run (US1)

A selection maps original placements to detached objects, with tempo, range, tail, Track destinations and return anchor. A library preview carries its existing library session separately. The project retains its latest valid revision and a pending edit independently of preview progress.

> A selection contains unique, nonblank, current timeline IDs. Its start and end are finite beats with 0 ≤ start < end. Tail is 0–60 seconds.

> At most one audition is pending and one is sounding. A run token identifies exactly one accepted start.

Request lifecycle is captured → preparing → staged → accepted → sounding → releasing → retired. Before acceptance, reject, cancel or supersede without displacing the current run. The native boundary decides cancellation races. After acceptance, explicit Stop, natural end or replacement releases only that run's sequencing. A late result cannot clear a newer run. A silent phrase still has an end. Natural completion includes the tail once. Stop clears the transport immediately and outstanding releases keep their resources.

## Source batch and event (US2–US3)

The detached source has canonical owner, placement, output mode, generator configuration and evaluated batch. Preserve ordinary typed p-fields until destination-specific validation. Existing Score grammar and limits still apply. Record self intent independently from numeric p1 and retain explicit post-processor routing. Copy events before transforms. The batch is reusable only inside its owning preparation or accepted revision.

> Mode is SCORE, AUDIO or BOTH. A generated source is CSOUND_SCORE or SCRIPT. Script language is JAVASCRIPT, PYTHON, CLOJURE or EXTERNAL.

> Event identity includes placement, repeat path and source row. Target kind is ordinary or self. Only self carries an occurrence reference.

## Occurrence, definition and activation (US3)

One occurrence belongs to a source placement path, Instance chain, repetition and performance run or cycle. Its full musical envelope and route survive clipping. Multiple notes can point to it. The current clock determines local phase. Compatible occurrences may share immutable definition content. Per-occurrence channel storage and phase are independent.

> Each occurrence has one owner, route and finite origin with positive finite span. Every surviving self note resolves to exactly one occurrence.

A version maps accepted source, expanded body, resource signature and routing to physical slots. A staged bundle contains definitions, contexts, notes, curves, controls, media and retirement references. It becomes admitted together or is discarded. A schedule pins versions until replaced or retired. Each attack acquires an additional exact voice lease. Released voices retain their contexts. Unreferenced slots return to the pool off the performer. Bounded reusable compiler cache entries are counted separately.

> Each activation pins one immutable definition generation until deinitialization. No address can be reused while leased.

## Control and Apply (US4)

The authored control maps to zero or more compatible active bindings. The owner may be a linked library source. A separate occurrence key prevents copying automation phase. Compare the entire authored curve with the last confirmed publication, including later points and disable transitions. A widget gesture captures its local phase once and edits the corresponding point through project history. The moving cursor and displayed values are transient. Keep authored revision, last accepted source, pending application, diagnostic and per-history-edge audible version references in main. Remove session overlays on confirmed close.

> Control identity requires the canonical Machine and stable parameter or widget ID. A preset batch is all-or-none.

> Application state is pending, preparing, applied, failed or restart-required. Only an accepted generation may replace the audible version.

Typing yields pending when different. Apply moves to preparing. On failure or dependency mismatch retain the last accepted version. Correction may retry. On success future attacks consult the accepted generation, including existing schedules. Undo or redo of an applied history edge reconciles its accepted counterpart. Unapplied edits remain inaudible.

## Performance inputs and release (US5 and all teardown)

Live uses managed voice tokens and trigger-relative time. Clip reservations carry a project crossing, Track, launched mode and effective cycle. One scene groups reservations for a single decision. New cycles fork phase. Rejected refreshes leave the previous accepted binding intact.

> One Live batch belongs to one input owner and cancellation epoch. One Clip candidate belongs to one reservation, instance and cycle.

Main keeps prepared-media leases through admission, cancellation acknowledgement and voice release. Unsubmitted candidates release immediately. Startup rollback and normal close share a retryable handle. Retrying resumes disposal without double-detaching controls or writing duplicate captures.

> Only confirmed retirement or successful host close frees admitted media. A failed close blocks replacement.

## Machine tables

The shared startup owns an ordered inventory of canonical owner IDs, display names, namespaces, expanded declarations and file preflight inputs. Owner IDs and emitted declarations participate in the fixed startup signature. Display names are diagnostic only. Warm preparations preserve this inventory across mute, subset audition, seek and reader extension until teardown. Only a new cold startup can establish a new inventory. No table numbers or temporary paths are persisted. The separate writable table lifetime is one sounding voice, including release, even when several attacks share an occurrence or immutable code.
