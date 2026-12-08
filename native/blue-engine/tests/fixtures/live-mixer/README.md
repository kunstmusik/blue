# Live mixer reference fixtures

The [Spec 130 probes](../../../../../specs/130-live-mixer-effects/probes/README.md)
generate ordinary Disk output from BlueData and independently render flat,
score-controlled Csound references. The reorder and cold probes were rerun
before registering the native tests, using macOS arm64, Csound 7.0 double
samples, 48 kHz, stereo, ksmps 16 and `CSOUND7RC=''`.

| Comparison | Frames | Exact PCM SHA-256 |
| --- | ---: | --- |
| Static generated Disk, flat and indexed | 3,088 | `7d20886fe72d06e3c61a9b5cfb516e1ac4632ac494a12bd234913a507490fccd` |
| Reorder at 384 and restore at 960 | 3,088 | `4902c80143a96801a32590fa51ad0587bdc2b75cc7bd248f23f85c15879043e4` |
| New UDO in an empty slot at 384 | 1,536 | `2b13452e103d525931875d612e3a44a6903b25b1b8ddfe8bea4a83a8e9287c4b` |

The October release (`67fc4649e57396bebae029249e789911b6483981`) and December
build (`1a2665f95a96996a24049d18a6bc7e8a24914693`) agree on the three checks.
Omitting the reorder, selecting the wrong send tap, or resetting the echo
diverges on the left at frame 384. Reusing an occupied slot without guarding
the startup registry writes diverges on the left at frame 400 on the October
release. Its PCM hash is
`0c4520c0360e67c6ea187d86be2cb7a21f31cab38064f716b52e892bee8a16b0`.

The probe sources stay in their original license scope. The native fixtures
in this directory are original Blue Engine test code.

## Native publication and tails

The normal test renders the native mixer under Csound's dummy output and checks
its exact stereo PCM against a separately written flat Csound orchestra using
the actual applied frames. The same session moves an effect across a send,
cuts an echo to a zero-input tail, restores that echo, moves the waveshaper
across strips, and restores the initial order. A misplaced send tap produces
different PCM. The tail test captures the ten-second drain at 44.1 kHz and 64
samples per control block. Its direct stock reference computes the final
10-millisecond fade at one sample per iteration. An early cutoff and duplicated
tail each change the result. Both tests use the native pre-device capture.

The warm reactivation test performs 140 remove and restore cycles using the
same precompiled, history-free processor and fresh control values. It steps
the native release clock between stock 64-sample blocks. The scope is the
explicitly verified history-free startup definitions. Stateful effects can
reattach while draining, and a request for expired stateful storage is refused.

| State | Owner and transition |
| --- | --- |
| Prepared | The control side owns the complete candidate and reserves the one pending slot. A matching cancel drops it on the control side. |
| Pending | The performance thread can claim it at the next block, or the control side can cancel before the claim. |
| Processing | The mixer reads the candidate in the same original Csound instance. It confirms processing at the end of the mixer instrument. |
| Applied | The completion publishes the actual block frame and revision. The control side records the outcome and releases the prior render plan. |
| Draining | An omitted owner receives zero input at its previous boundary. Expiry follows the native sample clock. |
| Ended | The running instance closes the slot. The prior applied receipts stay queryable until this generation is destroyed. |

## Stock same-instance cold research

The cold bank test opens the ordinary playback path with an empty mixer site.
The native sidecar prepares two copies of a new stateful effect inside the
original project Csound. Each copy uses its own numeric value, i-time string
value and delay state. The effect uses a nested UDO and reads an existing
project control global. A separately written stock reference matches every
sample through both insertions. An invalid delay initialization and a
deliberate control alias collision leave the prior chain audible. The
restoration test recycles the same physical rack through 40 stateful restores
with different initial values. It also exercises a live numeric edit, a
file-selector-style string edit, frozen tail values and a first-block Undo.
The October and December Csound builds pass the two tests.

The native sidecar admits the bank when Blue's generated marker and the stock
API are present. It can reserve 16 cold processors in the active, prepared or
draining states. Stock Csound offers no public removal API for UDOs. The native
bank budgets 256 actual retained UDO registrations, including private nested
definitions and registrations left behind by a failed semantic compile. The
original Opcode rack reinitializes fresh processor state independently of
that registry. Its failure fixture also checks an initializer that attempts
to write a project global, channel or table. Subsequent audio reads the
original global and table values.

A separate path reuses a stock Csound instrument number for leaf DSP in the
same project instance. An inaudible Csound cleanup note deletes the retired
manual instance. The worker waits for its deinit receipt and later performed
blocks before removing the old template and initializing a new one. The
native test compares the first audible block for 160 distinct bodies, followed
by a missing opcode and 1,025 repeated requests for the failed definition.
It then reserves and cancels further preparations until the compiler budget
declines a new body, and applies a revision using no compiler programs.
The October and December versions pass the leaf route. Nested UDOs use the
Opcode rack because the October runtime can retain an outdated instrument
number on a nested instance after a registry edit and fail during deinit.

The per-performance compiler budget includes every submitted stock program,
whether successful or failed, including instrument removal programs. It is
bounded at 1,024 programs and 16 MiB of input source. This also bounds work
whose allocations stock Csound retains beyond removal of an instrument
template. In a standalone 4,096-body recycling probe, December peak RSS rose
from 30.4 MB to 174.7 MB even though the number of registered dependencies
stayed stable. This budget tracks measured units of work and does not predict
the exact bytes allocated by arbitrary Csound plugins. A revision that only
uses existing prepared owners has no compiler cost.

The worker compiles in the original Csound instance and shares Csound's API
lock. `BLUE_LIVE_MIXER_PREP_TIMING=1` reports cleanup, synchronous stock compile
and total preparation time on stderr. The compile measurement includes time
waiting for the stock API lock. The tests here cover PCM and ownership.
Device callback timing is measured separately.

These probes distinguish the mechanisms available through stock Csound APIs.

- `same-instance-bank.py <library> realtime scalar` initializes a new UDO in
  a dormant global scalar opcode on the existing Csound instance. It next
  executes the processor in the sounding chain. October and December both
  processed the new stateful delay and retained the old sound until the
  swap. Their first two 64-frame blocks were silent with Csound
  `--realtime`. The same source started immediately without the flag.
  The existing Runtime Score host explicitly excludes that option.
  The array variant reached its preparation marker and failed at the first
  audible use because the effect object was uninitialized.
- `ugen-stage.py <library>` constructs a public UGen for the new UDO.
  Both stock builds crashed in `useropcdset` during UGen initialization.
  The test runs in an independent process.
- Compile `async-merge.cpp` with `clang++ -O2 -std=c++17`, and run the
  resulting executable with a library path and the number of pre-existing
  UDO definitions. It checks unchanged PCM and reports 80 individual
  normal-mode asynchronous installations. The parsing caller prepares the
  compiled state. The performing thread merges and frees the compiler state
  before running global initialization. These times are for the internal
  stock control-block call on macOS arm64 and do not measure a device callback.

| Pre-existing UDOs | October merge p99, µs | December merge p99, µs |
| ---: | ---: | ---: |
| 0 | 8.04 | 13.75 |
| 128 | 8.46 | 66.79 |
| 1,024 | 28.67 | 2,005.21 |
| 4,096 | 60.25 | 43,319.29 |

At 48 kHz and 64 samples the control block has 1,333.33 µs. The December
cases with 1,024 and 4,096 pre-existing definitions exceeded that budget
before any new effect initialized. The smaller measured merges do not
establish an allocation-free or bounded installation contract.

The warm status snapshot includes the last successfully mixed block, current
audible revision, authored site operation tokens and last applied request.
Active, draining and high-water values count DSP effects. The resident count
covers startup Csound allocations. An expired tail releases its audible
processing ownership even when a compiled stateful allocation stays resident
until the performance ends.

The scoped control test uses two separately bound stock Csound effects and an
independent PCM calculation. Moving one effect carries its numeric and string
values. The removed owner continues with its previous string value during the
drain. Its prepared restoration applies the current values before the first
restored block. The string fixture makes the rendered waveform depend on a
file-selector-style value's bytes. This proves string delivery and ownership.
Effects that reopen or initialize media at Csound i-time still require a
qualified resource and processor initialization path.
