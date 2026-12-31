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

## Original 1× inspection

The source baseline was `d9f773064b1ca45582061df9b72b97992e910e72` plus this study and concurrent desktop instrumentation. macOS 27.0.1 arm64 provided native offscreen 1× GPUI and simulated 1× Chromium. The Sine SHA-256 was `5aa4cb1bda9456faf10ad2fed085ed245d028b15e424cad378dad98fafe32f3f`.

The paired report passed fixture, route, image digest, detail and viewport checks. The inspected `capture.tsv` SHA-256 digests were `66b8bff498f17695e0d1d7fad45c179c0825a8109f08d2e6536b5edcb8a8528f` for GPUI and `0029ce263c8c3b5b71577ee6084d4c8369cc72b3d9c2648ac65333831adec950` for Chromium. A second Chromium run reproduced 13 of 15 PNG hashes. At 900 × 650 and 100%, the differing pixels fit inside a 12 × 1 area for Meter and 1 × 1 for Tempo. Use the hashes to identify the reviewed files, not as a bitwise stability guarantee.

After integrating the studies, GPUI reproduced the same manifest. The Chromium manifest SHA-256 was `454763c59e92be2937c36655a2a69ceac7eaad06b99205958b53b1a59e668234`. The constrained views varied in small background details and the wide Meter view in the Cancel hover fill. The checked drafts and focus states were unchanged.

**Ruler.** The GPUI menu opens Ruler Configuration by keyboard. Both views show Beats, secondary disabled, 24 fps and Cancel before OK. GPUI has a shorter frame and a bright primary button. The shared style makes the title and section hierarchy clear, with a visible outline on the focused selector. Electron also offers object and marker time-base conversion choices. GPUI's [ruler dialog](../src/workbench/timeline/timing/ruler.rs) changes display settings alone. The comparison does not establish conversion parity.

**Tempo and meter.** Both harnesses verify a focused local 105 BPM or 9/8 draft in the first row. The values, headings and footers fit in all three views. GPUI outlines both focused fields. Electron’s meter field has little visible focus emphasis despite verified DOM focus. GPUI uses Kit fields, stronger outlines, red Del, a bright OK and the shared title style. Electron's Tempo dialog exposes a time-unit selector and numeric stepper. GPUI displays the fixed Csound Beats unit. The project remains clean in GPUI, with identical on-disk fixture bytes after the run.

**Cancel.** The same Cancel action closes the historical tempo editor immediately. GPUI intentionally retains the draft behind a second frame. Its Keep Editing button has keyboard focus, verified by the rendered control snapshot. Discard Changes is red. The foreground frame covers part of the underlying editor title. Both actions and the question remain readable.

**Color.** The comparison isolates the production color picker in a centered Kit test dialog versus a positioned Electron popover. Compare the picker contents only. The shared starting hex is #467db6. Both have twelve presets in two rows, HSL 211/44/49 and a Hex field. One Tab from red moves to orange. The renderer checks the active DOM element. GPUI checks both sides of the orange fill for the focus band on eight scanlines. Two Tabs in a trial landed on yellow, so checking the visible ring matters. The darker GPUI separator keeps the ring distinct from the fill. The test frame and dimming do not represent a production popover placement.

**Revert.** GPUI wraps the warning over two lines and distinguishes the initial Cancel choice above Revert. No decision, active key delivery, sheet behavior or native screen reader output was tested.

## Dialog actions at 2×

Repeated on macOS 27.0.1 arm64 in dark mode at `0da3f6c34` with the local dialog changes. Native offscreen GPUI reported scale 2. The historical renderer used Chromium at scale 2. The Sine editor ran at 1200×768 at 100%, then 900×650 at both 120% and 100%. The comparison checked fixture, route, viewport, detail and image hashes on 15 pairs. The GPUI and Chromium capture manifest SHA-256 prefixes are `e7b54b1e867e194c` and `afeb8fc6afbad12c`.

- **Ruler Configuration** shows Beats, secondary disabled and 24 fps. The title, section labels, focused selector and footer fit at both target widths without scrolling. The shorter Blue form edits display settings only. Electron includes ScoreObject and marker conversions. Blue uses a darker footer and white text on navy Cancel and blue OK.
- **Tempo and meter** keep Add on the left and Cancel and OK together on the right. The 105 BPM and 9/8 drafts stay local. Cancel on the changed tempo map opens a second frame with Keep Editing and red Discard Changes. The editor remains visible behind it. Electron closes immediately.
- **Revert** has three additional GPUI-only captures. The dark Cancel button has the initial blue focus ring. Revert stays red. The new question and consequence each fit on one line. The driver takes no destructive action.
- **Permissions and MIDI** ran at 1200×900 and 900×768 at 100%. The two additional reports checked eight pairs plus eight GPUI-only captures, including permission requests and an invalid instrument ID. The permission footer emphasizes refusal and preserves the full grant labels. No script grant or external execution was required. Manifest prefixes in GPUI and Chromium order were `b317735e3ea04aff` and `8fa35f7ca237e771` for permissions, `0da8d7b5abc0532a` and `8733c59ba1403254` for MIDI.

## Remaining checks

Match pending edits and Revert on unlocked desktops in installed applications per the [decision guide](../../../docs/confirmation-dialogs.md). Check the remaining editor families, native picker placement, permission and export titles, extreme zoom, platform fonts, physical input and assistive technology independently. The Kit observations and screenshots here do not establish those properties.

## Keyboard line focus

Run with the [two-line fixture](line-focus.blue), a fresh study directory and the same revision and build steps above. Replace `--dialogs-audit` with `--line-focus-audit`, `dialogs.mjs` with [line-focus.mjs](../../../rust/parity/desktop-audit/line-focus.mjs) and `--case dialogs` with `--case line-focus`. The comparison checks both manifests against SHA-256 `863c0ac8c6c50d7ae829dd95050834f954e24ecd1a0b3edf4452fd11411c124c` for the fixture used here.

Both studies start on the red gain line's maximum field, then Tab onto the second line, green pan. The [native driver](../src/workbench/visual_audit/line_focus.rs) uses the placement key to inspect the LineObject and opens Score Object Editor. The renderer mounts the historical LineObjectEditor with the two loaded lines. In both, focus advances by simulated keyboard input without a project edit.

At the same macOS 1× conditions, the inspected GPUI and Chromium SHA-256 prefixes were `d6261f6eda71` and `bf5ef214dff1` at 1200 × 768 and 100%, then `2e377ce75fb1` and `fba07567cfb9` at 900 × 650 and 120%. The docked GPUI editor has less graph height than the isolated renderer. Both graphs show the rising and falling lines crossing halfway. The native table fits both limits with the maximum close to the right edge. The historical table needs horizontal scrolling for its range and link controls at this split width.

GPUI paints the focus outline around pan, keeps gain selected in the graph and exposes gain's editable fields. Enter or Space is required to switch lines so keyboard traversal alone preserves the current selection. Electron's first focusable control in the second row is the green swatch. The row's focus handler selects pan immediately, changing the graph emphasis. The renderer checks the actual focused button and selected heading. GPUI checks a row-sized focus border below the first row, the editable gain field and clean history. These checks do not verify physical Tab delivery or screen reader announcements.

## Permissions and import errors

Repeat the [paired study](README.md#compare-populated-desktop-views) in separate empty directories with `--permissions-audit`, `permissions.mjs`, `--case permissions` and then `--midi-import-audit`, `midi.mjs`, `--case midi`. Use the display scale from each manifest. Both studies use 1200 × 900 and 900 × 768 at 100%. Inspect all sections of each report.

- The permission report pairs Project Information on identical [Sine](../../../rust/fixtures/sine.blue) bytes under the name Study.blue. Only GPUI has the four display-only access rows, Scripts settings and project consent prompts. The report includes the latter views individually. The harness uses temporary copies with specific script objects, an absent helper and a continuation that fails if approved. It checks the dialog name, all three choices, initial refusal focus and an empty permission store. Never confirm the prompts. The generated path in Settings and Project Information changes with each temporary directory.
- The MIDI report pairs Settings, the two-channel Duet preview and Import after setting stream 0:0’s instrument ID to 0. GPUI parses a disposable format 0 file. Chromium receives a simulated preview. GPUI checks the retained zero and the new warning outline, while the renderer checks the exact message and rejects any commit attempt. Inspect the full warning, template ends, other stream and footer. Neither study requires hardware, a real profile, a script grant, an interpreter or an engine.

### Phase 404 observations

On Apple silicon macOS 27.0.1 at 1×, dark, base `ffdabf32c` with the audit changes, inspected eight pairs and eight GPUI-only frames. Chromium used the retained renderer with simulated 1×. The historical panel uses the space below Author for Notes. GPUI reserves space for the project path and local access controls. At 1200 all four Withdraw buttons fit beside their text. At 900 Java, External and Clojure wrap their buttons to another line without hiding the final action. The four Settings buttons stay aligned. All permission titles, warning lines, names, three choices and emphasized Don't Allow fit. External shows the literal command. Clojure names both repositories and shows `org.clojure/data.json 2.5.1`.

Both import dialogs retain 0 and 1, identify 0:0 above the table and leave Cancel and Import visible. GPUI calls it a stream and uses the warning color and outline for a correctable input. Chromium uses a tinted error strip. GPUI retains the selection boxes and grouping controls for per-import choices and leaves enough width for the full template. The historical 900-unit input cuts off the end of `<VELOCITY>`. The idle Settings views differ because the renderer has no MIDI service and GPUI places the import default on this page. Neither view establishes device status.

The four capture manifest SHA-256 prefixes were `9a7b5f821e8aba91` and `a3ad7ab4e06b825c` for Permissions, `4aa4be09cf115e09` and `8b3393007ec3fa3f` for MIDI, GPUI first. Repeating the study changed only the two GPUI views containing temporary paths at each size. Native menus, operating-system prompts, screen reader output, physical interaction, other zooms, 2× and other platforms remain separate checks.
