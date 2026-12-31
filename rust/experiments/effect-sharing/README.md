# Mixer effect storage experiment

The pre-experiment baseline is **f4017b047**. The retained implementation is
**Box**. [Measurements and rationale](../../../openspec/specs/rust-development/evidence.md#effect-storage-experiment)
cover all three versions. Use disposable exports for the experiment. Both
patches apply to the baseline individually. Applying them to the changed
production source would mix variants.

- **Baseline** clones the previous effect at every preparation step. Replaying
  a private effect swap also clones its boxed payload.
- **Box** keeps boxed effects and inverses. Value and definition changes reuse
  one detached candidate. Structural steps still compare their immediately prior
  state. A bypass compares the enabled flag before acquiring mutable access.
- **Arc** makes the same preparation changes and shares the active effect and
  private inverse. Bypass uses copy-on-write after the equality check. The public
  edit, projection and transfer formats are the same in all three versions.

All experiment code is original under the repository's GPL-3.0-or-later scope.
The Blue-authored [mixer insert study](../../fixtures/mixer-insert-study.blue)
was introduced in `59fbe7ed3`. Its two Gain effects share a display name and
have distinct controls and bindings. Preparation copies its authored bytes into
`study.blue` and derives `nested.blue` by inserting eight nested groups and 128
labels into the first effect. The study's Master Pre has 2 widgets, the nested version 138.
Both have 61 bytes of code, 57 bytes of comments and 68 bytes of UDO text.

The [patterns project](../../../examples/general/patternsLayerGroupExample.blue)
remains in the licensed example tree. Preparation copies it into the scratch
directory. Its five effects include a single ReverbSC, with 7 widgets, 164
bytes of code and empty comments and UDO text. The control is feedback
(`bsb-1`). The study uses gain (`pre-knob`). For both, the fixed document
prefix is `effect-sharing`. No random input or project script is used.
The five-step batch sets 0.5, 0.625, 0.875 and 0.75, then replaces the
definition. The rejection case changes its output count to 257.

| Input                          |     Bytes | SHA-256                                                            |
| ------------------------------ | --------: | ------------------------------------------------------------------ |
| `study.blue`                   |      5494 | `c5acfb7d75293382fa2edf55c2cd80711726974d5232fa6eab72debf5c65a6d6` |
| `nested.blue`                  |     28437 | `0201a24b378c47377d738d79d4d75758d3ef8baa179af53de9973a209f5f0a8f` |
| `study.json` and `nested.json` | identical | `7f471b0edafacaf89ed8fd7b04e29930f510124d22723485ec95fe07fca76a2b` |
| `patterns.blue`                |    593046 | `0cfe2d0b432f694b8d01c0a4e00a8f8a22d5670728f585fc644acf336a578104` |
| `patterns.json`                |           | `bb9fcc3c2108d3875f9a4921c221f6e6c3b77379db16a294fd7ed8bfa270409e` |

## Run

Start at the current repository root with the portable compiler first on
PATH. Use a fresh temporary directory for each of `base`, `box` and `arc`.
The baseline uses the original test fixture locations. This example overlays
the opt-in harness and tests without changing the checkout.

```sh
variant=arc
original="$PWD"
scratch="$(mktemp -d)"
git archive f4017b047 | tar -xf - -C "$scratch"
cd "$scratch"
cp -R "$original/rust/experiments" rust/
cp "$original/rust/crates/blue-data/examples/effect_sharing.rs" rust/crates/blue-data/examples/
sed 's|../../../fixtures/mixer-insert-study.blue|mixer-insert-study.blue|' \
  "$original/rust/crates/blue-data/tests/effect_snapshots.rs" > rust/crates/blue-data/tests/effect_snapshots.rs
if test "$variant" != base
then
  git apply "rust/experiments/effect-sharing/$variant.patch"
fi

export CARGO_TARGET_DIR=/path/to/disposable/target
cargo test --manifest-path rust/Cargo.toml --locked -p blue-data \
  --test effect_editing --test effect_transfer --test effect_snapshots --test mixer_inserts
cargo build --manifest-path rust/Cargo.toml --locked --release -p blue-data --example effect_sharing

"$CARGO_TARGET_DIR/release/examples/effect_sharing" prepare \
  rust/crates/blue-data/tests/mixer-insert-study.blue examples/general/patternsLayerGroupExample.blue /path/to/inputs
"$CARGO_TARGET_DIR/release/examples/effect_sharing" run /path/to/inputs 3 12 > native.jsonl

cargo build --manifest-path rust/Cargo.toml --locked --release \
  --target wasm32-unknown-unknown -p blue-data-wasm
wasm-bindgen --target nodejs --out-dir /path/to/node-bindings \
  "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/blue_data_wasm.wasm"
node rust/experiments/effect-sharing/wasm.mjs /path/to/node-bindings/blue_data_wasm.js \
  /path/to/inputs 3 12 > wasm.jsonl
```

Use the baseline executable to prepare the shared inputs once. Select a
separate empty Cargo target for each version or rebuild and copy the complete
artifacts sequentially. The native example uses the system allocator and
forwards allocation, zeroed allocation, reallocation and deallocation. It
also pays for a relaxed counter-enabled check on each allocator call.

Before measuring, use the full checkout parity workflows on each version to
check native Rust, Node WASM and Chromium WASM against live TypeScript. The
Node measurement also emits canonical XML and CSD digests for each operation.
Compare those records across versions. Alternate the three versions on the
same quiet machine. Retain raw JSONL and report the median and spread. The
modules do not invoke Csound or schedule a desktop paint.

For the GPUI probe, copy the current
`apps/blue/src/workbench/{effects/definition.rs,mixer/view.rs,mixer_test/paint_measurement.rs}`
into the corresponding paths under `apps/blue-gpui/src/workbench/` in each
`f4017b047` export. In the baseline
`mixer_test.rs`, insert `pub(super) mod paint_measurement;` after
`mod number;`. Keep its original study include. Use the desktop compiler
and a separate desktop target. Enable the ignored test explicitly.

```sh
BLUE_EFFECT_GPUI_INPUTS=/path/to/inputs cargo test --locked \
  --manifest-path apps/blue-gpui/Cargo.toml effect_definition_paint_probe -- --ignored --nocapture
```

## Read the results

- Forward operations start with a fresh loaded project. Timings exclude loading,
  patch construction and the optional retained reader. Cases are a control
  edit, definition replacement, a batch of four controls and a definition,
  a batch rejected on its last definition, effective bypass and unchanged
  bypass. Native reports document clone, effect-only projection, the clone
  plus projection used by the GPUI draft, and CSD generation separately.
- Each native replay sample undoes and redoes 1,000 single-control edits,
  alternating between 0.75 and 0.25. Divide each elapsed time by
  `edits_per_sample` for a per-edit estimate. The allocation pass records the
  signed difference in live requested heap bytes from the already loaded
  document to 1,000 held undo records, then samples again after releasing them.
  The allocated history vector is included. The prepared inputs are outside
  the counter, and no additional document reader or serialized result is held.
  A negative residual can arise when the final document uses less allocation
  than the starting document. These counts describe live requested allocation
  sizes. Resident memory and allocator capacity are different measures.
- WASM uses the public `Project.applyMixer`, which receives encoded JSON and
  releases the inverse. The reported call includes string transfer, Rust
  decoding and result transfer. JS encoding is measured separately. This
  adapter provides no retained document clone or native history interface.
