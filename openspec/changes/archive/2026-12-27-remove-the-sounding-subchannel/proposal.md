## Why

A supported shared path can remove a delay. Removing its entire Subchannel must also reconcile the incoming Send and routing controls.

## What Changes

Admit removal of the single saved Subchannel containing its original enabled Pre delay. Retarget the surviving manual Post Send to Master and restore the authored graph through Undo.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Remove and restore a sounding Subchannel

## Impact

Reject direct instrument writes, protected automation, ambiguous references, unsafe transitions during a fade and unrelated changes. Multiple incoming edges require separate qualification.
