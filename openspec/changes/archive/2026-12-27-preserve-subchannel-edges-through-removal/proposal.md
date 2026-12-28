## Why

A Subchannel can receive both the main output of a channel and independent Sends, and can feed another Subchannel. Losing a disabled or outgoing Send may be inaudible until Undo or re-enable.

## What Changes

Exercise the running Score path on separate main output, incoming Pre and Post, disabled Send and outgoing Send cases, including the combination. Retarget only surviving inputs to Master, remove the deleted strip’s own Sends and retain their identities for Undo.

## Capabilities

### Modified Capabilities

- `csd-generation` — Keep the fixed profile closed to Subchannel Pre Sends and preserve the ordered path for eligible saved Send chains.

- `host-execution` — Preserve Send and output ownership through Subchannel removal

## Impact

Keep the single saved delay profile independent. Stateful processors and additional shared profiles need their own checks. No visibility changes, hardware or permission expansion.
