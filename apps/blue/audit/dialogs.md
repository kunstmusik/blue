# Sine dialog and focus comparison

## Reproduce

Follow the [paired study prerequisites](README.md#compare-populated-desktop-views) from the repository root. Use a separate empty study directory for each density. The [native driver](../src/workbench/visual_audit/dialogs.rs) embeds [Sine](../../../rust/fixtures/sine.blue) at compile time. The [isolated Electron renderer](../../../rust/parity/desktop-audit/dialogs.mjs) reads it at capture time. Both manifests must match the current project's SHA-256.

```sh
node rust/toolchain.mjs gpui build --locked --features visual-audit --bin Blue
study=$(mktemp -d /private/tmp/blue-dialogs.XXXXXXXX)
mkdir "$study/gpui" "$study/electron" "$study/home"
revision=$(git rev-parse HEAD)
HOME="$study/home" apps/blue/target/debug/Blue --dialogs-audit "$study/gpui"
scale=$(awk -F '\t' 'NR == 2 {print $7}' "$study/gpui/capture.tsv")
node rust/parity/desktop-audit/dialogs.mjs "$study/electron" "$scale"
python3 -B apps/blue/audit/compare.py "$study/gpui" "$study/electron" "$study/review.html" \
  --case dialogs --platform macOS --gpui-revision "$revision" --electron-revision "$revision"
python3 -B -m unittest discover -s apps/blue/audit
```

Review the fifteen pairs and inspect the three separate `gpui-*/Revert.png` files. The native driver opens the real GPUI prompt directly and never confirms it. The historical Revert decision requires Electron main and an OS sheet. The report deliberately excludes that comparison. Do not substitute an in-app confirmation or a simulated density for a native one.

The study uses dark appearance at 1200 × 768 and 100%, then 900 × 650 at 120% and 100%. The 120% reference uses 750 × 542 CSS pixels. At 2× this produces one extra physical row. The native viewport stays fixed. GPUI renders the full workbench. Chromium isolates Score without the surrounding docks and transport.

## Inspection

The source baseline was `d9f773064b1ca45582061df9b72b97992e910e72` plus this study and concurrent desktop instrumentation. macOS 27.0.1 arm64 provided native offscreen 1× GPUI and simulated 1× Chromium. The Sine SHA-256 was `5aa4cb1bda9456faf10ad2fed085ed245d028b15e424cad378dad98fafe32f3f`.

The paired report passed fixture, route, image digest, detail and viewport checks. The inspected `capture.tsv` SHA-256 digests were `66b8bff498f17695e0d1d7fad45c179c0825a8109f08d2e6536b5edcb8a8528f` for GPUI and `0029ce263c8c3b5b71577ee6084d4c8369cc72b3d9c2648ac65333831adec950` for Chromium. A second Chromium run reproduced 13 of 15 PNG hashes. At 900 × 650 and 100%, the differing pixels fit inside a 12 × 1 area for Meter and 1 × 1 for Tempo. Use the hashes to identify the reviewed files, not as a bitwise stability guarantee.

After integrating the studies, GPUI reproduced the same manifest. The Chromium manifest SHA-256 was `454763c59e92be2937c36655a2a69ceac7eaad06b99205958b53b1a59e668234`. The constrained views varied in small background details and the wide Meter view in the Cancel hover fill. The checked drafts and focus states were unchanged.

**Ruler.** The GPUI menu opens Ruler Configuration by keyboard. Both views show Beats, secondary disabled, 24 fps and Cancel before OK. GPUI has a shorter frame and a bright primary button. The shared style makes the title and section hierarchy clear, with a visible outline on the focused selector. Electron also offers object and marker time-base conversion choices. GPUI's [ruler dialog](../src/workbench/timeline/timing/ruler.rs) changes display settings alone. The comparison does not establish conversion parity.

**Tempo and meter.** Both harnesses verify a focused local 105 BPM or 9/8 draft in the first row. The values, headings and footers fit in all three views. GPUI outlines both focused fields. Electron’s meter field has little visible focus emphasis despite verified DOM focus. GPUI uses Kit fields, stronger outlines, red Del, a bright OK and the shared title style. Electron's Tempo dialog exposes a time-unit selector and numeric stepper. GPUI displays the fixed Csound Beats unit. The project remains clean in GPUI, with identical on-disk fixture bytes after the run.

**Cancel.** The same Cancel action closes the historical tempo editor immediately. GPUI intentionally retains the draft behind a second frame. Its Keep Editing button has keyboard focus, verified by the rendered control snapshot. Discard Changes is red. The foreground frame covers part of the underlying editor title. Both actions and the question remain readable.

**Color.** The comparison isolates the production color picker in a centered Kit test dialog versus a positioned Electron popover. Compare the picker contents only. The shared starting hex is #467db6. Both have twelve presets in two rows, HSL 211/44/49 and a Hex field. One Tab from red moves to orange. The renderer checks the active DOM element. GPUI checks both sides of the orange fill for the focus band on eight scanlines. Two Tabs in a trial landed on yellow, so checking the visible ring matters. The darker GPUI separator keeps the ring distinct from the fill. The test frame and dimming do not represent a production popover placement.

**Revert.** GPUI wraps the warning over two lines and distinguishes the initial Cancel choice above Revert. No decision, active key delivery, sheet behavior or native screen reader output was tested.

## Remaining checks

Repeat the ruler study on a native 2× display. Match pending edits and Revert on unlocked desktops in installed applications per the [decision guide](../../../docs/confirmation-dialogs.md). Check the remaining editor families, native picker placement, permission and export titles, extreme zoom, platform fonts, physical input and assistive technology independently. The Kit observations and screenshots here do not establish those properties.

## Keyboard line focus

Run with the [two-line fixture](line-focus.blue), a fresh study directory and the same revision and build steps above. Replace `--dialogs-audit` with `--line-focus-audit`, `dialogs.mjs` with [line-focus.mjs](../../../rust/parity/desktop-audit/line-focus.mjs) and `--case dialogs` with `--case line-focus`. The comparison checks both manifests against SHA-256 `863c0ac8c6c50d7ae829dd95050834f954e24ecd1a0b3edf4452fd11411c124c` for the fixture used here.

Both studies start on the red gain line's maximum field, then Tab onto the second line, green pan. The [native driver](../src/workbench/visual_audit/line_focus.rs) uses the placement key to inspect the LineObject and opens Score Object Editor. The renderer mounts the historical LineObjectEditor with the two loaded lines. In both, focus advances by simulated keyboard input without a project edit.

At the same macOS 1× conditions, the inspected GPUI and Chromium SHA-256 prefixes were `d6261f6eda71` and `bf5ef214dff1` at 1200 × 768 and 100%, then `2e377ce75fb1` and `fba07567cfb9` at 900 × 650 and 120%. The docked GPUI editor has less graph height than the isolated renderer. Both graphs show the rising and falling lines crossing halfway. The native table fits both limits with the maximum close to the right edge. The historical table needs horizontal scrolling for its range and link controls at this split width.

GPUI paints the focus outline around pan, keeps gain selected in the graph and exposes gain's editable fields. Enter or Space is required to switch lines so keyboard traversal alone preserves the current selection. Electron's first focusable control in the second row is the green swatch. The row's focus handler selects pan immediately, changing the graph emphasis. The renderer checks the actual focused button and selected heading. GPUI checks a row-sized focus border below the first row, the editable gain field and clean history. These checks do not verify physical Tab delivery or screen reader announcements.
