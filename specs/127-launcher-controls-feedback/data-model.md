# Standalone performance state

## Ownership

| Entity | Identity and lifetime | Data and rules |
| --- | --- | --- |
| Authored source | Existing document, scene, bin and root Track group/Track IDs | BlueData and ProjectHistory own content, loop mode, launch grid and edit history. Row order, labels, instrument number and file spelling are unsuitable identities. |
| Performance | Opaque main-issued performance ID tied to the document session, then to the admitted native owner (session ID, generation) | First-launch preparation exposes a provisional handle so it can be cancelled before engine start. The established owner persists through silent bars and ends on Transport Stop, engine loss or project replacement. Handles never carry into another performance. |
| Launch instance | Positive native instance ID within the performance | Record launch origin and Track, independent of the grid selection. Retriggering the same bin can create both an outgoing and incoming instance. |
| Stop intent | Performance, Track and exact outgoing instance/stop revision | Main keeps the accepted intent and origin grid. A stop revision is positive and no greater than the applied revision when confirmed. Repeating a pending stop preserves its boundary. |
| Audible cycle | Instance and native prepared-content revision | Keep mappings needed for active, queued or accepted replacement content. Release an unpublished lease on cancellation. Published private audio follows the existing performance lifetime. Identity may survive unrelated publications. |
| View snapshot | Document session, performance ID, increasing projection sequence | Contains capability, freshness, instance states, contributing rows and the source mapping needed for the bin editor. Apply a newer reset immediately. Late broadcasts, initial reads and timers cannot restore an old owner. |
| Eligibility assessment | Current document ID, session, revision, media anchor, selected bin/scene and local request generation | Read-only, selection-scoped and cancellable. A scene response identifies the affected Track and bin for each local blocker. An edit, relink or Save As invalidates pending work. A new explicit check reads the current state. |

## State transitions

- A launch intent is waiting for preparation, queued at the engine, active, then complete. Only confirmed queued and active instances appear as those states. A preparation can fail or be superseded before it changes the applied performance.
- A scoped stop supersedes older targeted start intents, even behind another preparation. Cancel an unpublished intersecting multi-Track scene as one unit. A confirmed active target may enter pending stop and remains active until release. Cancelling the matching intent returns it to ordinary active state. A completed instance stays complete. A newly admitted launch can supersede a pending stop on its Track.
- Stop All replaces earlier individual stops on every still-sounding target with its common boundary. Repeating that Stop All with the same covered targets preserves it. A repeated individual Track Stop or an unrelated command also preserves the existing boundary. A target with only a pending start becomes idle. An established session with no active instances continues counting frames.
- An active edited loop can reference both its audible cycle and a replacement revision. At the old cycle's wrap the native cursor changes the playing revision. Resolve source, direction and length against that revision. Retire unreferenced display mappings. A change of phase or content stamp does not establish that Csound has closed a file. Hold published private files until the performance has stopped and its readers have closed. [AudioClip lifetime](../126-audio-clip-tempo-sync/contracts/playback.md)
- Scene membership counts active instances, including an intentional empty loop or a rest. It excludes queued starts, completed instances, release tails and action cells with no source. Deduplicate originating scene IDs. Silence has zero contributors, a single scene has one, and mixed playback has two or more.
- An explicitly requested eligibility report goes to Project Messages. Include a reason for each blocking or outstanding check and a remedy for a blocker. Only launch admission can accept a performance.

## Timing and media

The supported profile is a constant effective tempo, two output channels, 44,100 or 48,000 output frames per second and a 64-frame block. A status observation holds at most 128 instances. A playing row carries an audible revision and positive cycle duration with `0 <= phaseFrames < cycleFrames`. Frame fields use output frames. Queued rows have no audible phase. Use a common rounding rule at the wire boundary, and sample the post-dispatch cursor at the identified block start. Compare projected positions at that reported frame.

Main retains the verified original media identity, native sample rate, rounded excerpt bounds, reader offset, loop behavior, direction and actual prepared output duration as applicable. An editor may display an old audible mapping while a trim on the same media awaits a wrap. It hides a mismatched or unavailable source. The edit cursor and viewport remain view-owned.
