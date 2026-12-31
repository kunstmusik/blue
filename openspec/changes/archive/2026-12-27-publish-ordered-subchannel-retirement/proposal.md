## Why

An ordinary Score needs one audible revision for deleting a saved Subchannel with both saved and live inserts. A route-only update could leave a delay sounding. A rack-only update could lose the surviving Sends.

## What Changes

Publish the validated strip and processor difference together. Restore the authored strip on Undo with fresh processing state and enable the restored bypassed gain on a later edit. Prove the held stereo signal at each acknowledged change.

## Capabilities

### Modified Capabilities

- `host-execution` — Retire and restore a saved Subchannel’s ordered processors in one Score routing publication.

## Impact

Depends on `project-ordered-subchannel-retirement`. Reuse the existing native row protocol and delivery worker. Keep unsupported shared sessions, arbitrary effect definitions and unqualified automation outside admission. Desktop interaction and physical output require separate evidence.
