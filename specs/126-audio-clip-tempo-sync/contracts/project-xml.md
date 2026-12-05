# Contract — AudioClip XML and compatibility

## Accepted forms

The `audioClip` root is unchanged. Without an `audioTiming` child, use historical native playback and emit the existing canonical XML. Current and historical `startTime`/`start` and `subjectiveDuration`/`duration` follow the existing class reader, including its conflicting-alias diagnostics. Existing source extent, repetition, typed timing, fades and names survive. No project version or parent container is needed to read an AudioClip.

A bounded excerpt adds one optional child with this exact shape. This example selects seconds 6–8 and fits them to four beats. The parent’s existing `fileStart` is 6 and its typed `subjectiveDuration` is four beats.

```xml
<audioTiming version="1" mode="sync" endSeconds="8" sourceBpm="120"/>
```

- Exactly one of this child is permitted when present. Attributes `version`, `mode` and `endSeconds` are required. `sourceBpm` is required in sync and optional in original. The child has no nested elements or significant text.
- Accept finite numbers and the constraints in the [data model](../data-model.md). Check the parent’s S and typed duration after reading all siblings. Bounded Original is seconds-based and Sync is beat-based. Compare the derived duration using absolute tolerance `max(1e-9, 8 × Number.EPSILON × abs(expected))` in its own unit. Canonical writes use the derived value. Verify media length against the actual file separately at use time.
- Reject duplicate children, unsupported version, unknown fields, malformed numbers, conflicting duration, or a position outside the allowed source range. Report owner and field before activating/importing/saving a partially decoded result. A missing file is a media diagnostic and retains a well-formed excerpt.
- Emit the optional child only for an explicitly bounded item. Use the same codec for Track XML, Clips XML and standalone clipboard XML. Independent copies receive independent value data. File paths stay in their existing field. Temporary audio, measured waveforms and document/engine identifiers have no XML representation.
- The historical project migrator runs on raw XML and calls the usual Track/AudioClip reader afterwards. Standalone `<audioClip>` needs neither a project nor synthetic migration. Library Instruments, Effects, BlueShare resources, Java AudioFile and Blue Live keep their existing entry-point rules. Older writers without the 3.1 extension cannot reliably preserve opted-in settings. [Legacy fixtures](../../../packages/blue-data/src/migration/fixtures/track-layer/) · [AudioClip codec](../../../packages/blue-data/src/score/audio/audio-clip.ts)
