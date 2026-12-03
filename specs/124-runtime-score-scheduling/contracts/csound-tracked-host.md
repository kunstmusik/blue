# Optional Csound Tracked Host Contract

## ABI and scope

The upstream extension adds seven public C symbols to `include/csound.h` with Csound's ordinary export and C calling convention. Existing symbols, public layouts and plugin function-table offsets are preserved. The engine appends one table pointer at the end of its private `CSOUND` layout and uses the existing engine-private pointer in `INSDS` to associate a record with a voice. Blue resolves all seven symbols as one optional group.

```c
int32_t csoundGetTrackedEventInfo(uint32_t infoSize, CsoundTrackedEventInfo *info);
int32_t csoundPrepareTrackedEvents(CSOUND *, uint32_t capacity);
int32_t csoundDispatchTrackedEvent(CSOUND *, uint64_t triggerId,
                                  const cs_float *fields, uint32_t fieldCount);
int32_t csoundGetTrackedTrigger(CSOUND *, uint64_t triggerId,
                               CsoundTrackedTriggerResult *result);
int32_t csoundGetTrackedActivation(CSOUND *, const CsoundTrackedActivation *, uint32_t *state);
int32_t csoundReleaseTrackedActivation(CSOUND *, const CsoundTrackedActivation *, uint32_t *state);
int32_t csoundAcknowledgeTrackedEvent(CSOUND *, uint64_t triggerId);
```

| Type | Exact ABI v1 layout in native byte order |
| --- | --- |
| `CsoundTrackedEventInfo` | Ten `uint32_t` fields, 40 bytes. `abiVersion` (1), `infoSize` (40), `handleSize` (24), `triggerResultSize` (40), `sampleBytes` (`sizeof(cs_float)`), `calculationBytes` (`sizeof(cs_double)`), `capabilities` (7), `maxRecords` (4096), `maxPfields` (1998), `reserved` (0). |
| `CsoundTrackedActivation` | `uint64_t epoch`, `uint64_t generation`, `uint32_t slot`, `uint32_t reserved` (0), 24 bytes. Slots are zero-based. |
| `CsoundTrackedTriggerResult` | `CsoundTrackedActivation activation`, `uint64_t triggerId`, `uint32_t state`, `int32_t detail`, 40 bytes. The activation is all-zero when no voice became ready. `detail` is zero or the Csound-side error at init. |

Discovery requires no instance. Pass an exact 40-byte size. Blue requires version 1, exact sizes, 8-byte samples and calculations, zero reserved and all three capability bits (`0x1` synchronous due dispatch, `0x2` exact release, `0x4` terminal retention). A caller supplies correctly sized outputs to the other functions under the discovered version. API status values are `0` success, `-1` invalid argument or event, `-2` unsupported mode or missing preparation, `-3` capacity exhausted, `-4` stale activation, `-5` busy, `-6` unknown or reclaimed trigger, `-7` engine fault requiring reset, and `-8` trigger ID already consumed. Output parameters are written on success only. Trigger outcome values are `1` activated, `2` initialization failed, `3` successful no-voice. Activation states are `1` sounding, `2` releasing, `3` finished.

The first enabled profile covers qualified finite numeric starts and exact release serialized with the performance boundary. Establish separate capabilities for named/string, held/tied, initialization-only, authored turnoff, fine-grained scheduled dispatch or other execution modes before enabling them. Blue keeps musical scheduling, source and document identities and transport state. Csound controls activation outcomes and handles.

| Capability | Semantic requirement |
| --- | --- |
| **Discover** | Return versioned, size-checked API information, numeric representation, flags and hard limits. A partial symbol group cannot enable the runtime mode. |
| **Prepare** | Call after `csoundStart` succeeds and before dispatch. Allocate 1–4096 records away from the performance loop. A second prepare in the same epoch is busy. Preparation rejects incompatible numeric modes, `--realtime` async initialization, parallel performance, beat-mode score timing and `--sample-accurate`. Keep the engine open for the duration of the scheduling session. |
| **Dispatch a due event** | Accept 3–1998 finite numeric p-fields beginning at authored p1. Require numeric positive p1 selecting a local instrument and positive p3. Dispatch zero or more already-due events in caller order outside `csoundPerformKsmps`, before the block that should first render them. p2 stays authored. Lifetime scheduling uses the current engine boundary instead of p2. Preserve p1 and the remaining fields. Suppress held-note tie reuse. Reject targets configured to steal voices through `maxalloc` before reserving a record. A new accepted ID must be strictly greater than every previously accepted nonzero ID in the epoch. A capacity or validation rejection reserves nothing and permits retry. |
| **Observe the activation result** | A successful dispatch synchronously records activation, initialization failure or a successful no-voice. Publish a handle only after initialization and readiness. An instrument that turns itself off during initialization has no sounding handle. No accepted request can first sound in a later block after dispatch reported no voice. |
| **Observe an activation** | Validate epoch, slot and generation and return sounding, releasing or finished. Finished includes instrument deinitialization. |
| **Release** | Validate the handle before selecting the exact voice. Apply its existing Csound release behavior or finish immediately if it has no release tail. Return the resulting state. A repeated release of a releasing or finished voice returns its state without extending the tail. |
| **Acknowledge** | Reclaim by trigger ID after there is no associated live voice or cleanup left. Return busy while the voice or its cleanup still owns the record. Keep outcome and activation observations until acknowledgment. An acknowledged handle is stale. |

## Lifetime and enablement

- The host serializes tracked calls with performance, synchronous and asynchronous orchestra changes, reset and teardown for each instance. Call from the performance owner between control blocks, without callback reentry. Existing live events continue through the existing Csound API. Csound allocates the table once at preparation, then performs bounded record and trigger lookup. Existing instrument creation, initialization and release have their normal Csound costs.
- Each prepared table has an epoch unique within the loaded library's lifetime that identifies its owning Csound instance and reset interval. Reusing a record increments its generation without wrapping. Reset and instance destruction remove the old table. A stale or foreign handle cannot select a replacement even when the target and storage match. Blue destroys its Csound instances and drops all handles before unloading the library. Handles cannot cross a library unload or move between separately loaded libraries.
- A record enters the table on accepted dispatch. Initialization publishes an activated handle or a no-voice outcome. A voice can go from sounding to releasing to finished, or finish directly. Finished and no-voice records stay reserved until acknowledgment. Engine faults require discarding the epoch through reset before resuming dispatch.
- Before enablement, test three overlapping finite voices with identical authored `p1`, targeted release of the middle voice and real completion after its tail. Check stale handle reuse, unload/reload, negative paths, saturation, numeric ABI mismatch, and precompiled hosts and opcode plugins on supported builds. Consult the [quickstart](../quickstart.md) and [source evidence](../research.md#evidence-and-provenance).
