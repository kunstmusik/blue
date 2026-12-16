# Contract — AudioClip XML and compatibility

## Accepted forms

The `audioClip` root is unchanged. Without an `audioTiming` child, use native Original speed with the historical source offset, repetition and gate. An item without either extension emits the existing canonical XML. Current and historical `startTime`/`start` and `subjectiveDuration`/`duration` follow the existing class reader, including its conflicting-alias diagnostics. Existing source extent, repetition, typed timing, fades and names survive. No project version or parent container is needed to read an AudioClip.

A bounded excerpt uses the optional `audioTiming` child. This example selects seconds 6–8 and fits them to four beats. The parent’s existing `fileStart` is 6 and its typed `subjectiveDuration` is four beats.

```xml
<audioTiming version="1" mode="sync" endSeconds="8" sourceBpm="120"/>
```

- Exactly one of this child is permitted when present. Attributes `version`, `mode` and `endSeconds` are required. `sourceBpm` is required for `sync` and `repitch` and optional for `original`. The child has no nested elements or significant text.
- Accept finite numbers and the constraints in the [data model](../data-model.md). Check the parent’s S and typed duration after reading all siblings. Bounded Original is seconds-based. Sync and Re-Pitch use the calibrated beat duration. Compare the derived duration using absolute tolerance `max(1e-9, 8 × Number.EPSILON × abs(expected))` in its own unit. Canonical writes use the derived value. Verify media length against the actual file separately at use time.
- Reject duplicate children, unsupported version, unknown fields, malformed numbers, conflicting duration, or a position outside the allowed source range. Report owner and field before activating/importing/saving a partially decoded result. A missing file is a media diagnostic and retains a well-formed excerpt.
- Emit the optional child only for an explicitly bounded item. Use the same codec for Track XML, Clips XML and standalone clipboard XML. Independent copies receive independent value data. File paths stay in their existing field. Temporary audio, measured waveforms and document/engine identifiers have no XML representation.
- The historical project migrator runs on raw XML and calls the usual Track/AudioClip reader afterwards. Standalone `<audioClip>` needs neither a project nor synthetic migration. Library Instruments, Effects, BlueShare resources, Java AudioFile and Blue Live keep their existing entry-point rules. Older writers without these AudioClip fields cannot reliably preserve opted-in settings. [Legacy fixtures](../../../packages/blue-data/src/migration/fixtures/track-layer/) · [AudioClip codec](../../../packages/blue-data/src/score/audio/audio-clip.ts)

## Background color

An AudioClip owns its optional `backgroundColor` element. The default packed
color remains `4210752` (`#404040`). The canonical form is a signed 32-bit
decimal ARGB integer from `-2147483648` through `2147483647`. The reader also
accepts the previous Blue writer's unsigned decimal spellings from
`2147483648` through `4294967295` and preserves the same 32 bits as the
corresponding signed integer. For example, `4293870660` becomes `-1096636`
for `#ef4444`. Previously accepted positive RGB integers keep their values.

The class-local reader validates one complete decimal integer before
normalizing it. Malformed or out-of-range values reject the enclosing
resource with a `backgroundColor` diagnostic. The same normalization applies
to Score Tracks, migrated Audio Layers, Clips bins and standalone clipboard
items. It needs no project version. Model edits accept both valid integer
ranges and immediately store the signed value. Copies and canonical saves
retain the packed bits. [Historical color evidence](../research.md#background-color-compatibility)

## Audio processing

The optional `audioProcessing` child accepts one instance in the same `audioClip` root. Its only required attribute is `version="1"`. It has no nested elements or significant text.

| Attribute | Default | Accepted values and behavior |
| --- | --- | --- |
| `gainDb` | 0 dB | Finite decibels from −48 through +24. Scales the clip signal by 10 raised to gain divided by 20. Normalize stores its resulting gain here. |
| `transpose` | 0 | Integer semitones from −48 through +48. |
| `detune` | 0 | Finite cents from −100 through +100. |
| `reverse` | `false` | Literal `true` or `false`. Reverses the traversal while preserving its authored duration. |
| `invertPolarity` | `false` | Literal `true` or `false`. Multiplies the selected channels by −1. |
| `channelMode` | `stereo` | `stereo` preserves left and right, `mono` copies their average to both outputs, `left` or `right` copies that channel to both outputs, and `swap` exchanges them. A mono recording supplies the same signal to either side. |

The combined pitch multiplier in Original and Sync is `2^((transpose + detune/100)/12)`. Re-Pitch derives pitch from project BPM divided by source BPM and retains stored transpose/detune without applying them. Routing, polarity, gain and direction apply in all three modes before the existing Track mix. Playback verifies the media and supported reader layout before using original paths or preparing private files.

Reject duplicate elements, unsupported versions, unexpected attributes, malformed or out-of-range numbers, nonliteral booleans and unknown channel values before accepting the project or resource. The writer emits only nondefault fields and omits an entirely default processing element. Track, Clips and standalone clipboard use the same codec and copy the authored primitive values. The format is additive in Blue 3.0.0, including version-1 projects created during development. Earlier Blue writers can lose the extension or reject Re-Pitch, so a supporting Blue version is required for lossless editing.
