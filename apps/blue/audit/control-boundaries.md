# Score and Blue Live control boundaries

Phase 396 compares the `restore-desktop-control-boundaries` change at both requested sizes. The reference renders the historical Electron panels in isolated Chromium. GPUI renders the full workbench in native macOS offscreen windows. Compare the panel contents relative to their top edges. The transport, dock tabs and bottom rail account for the vertical offset and reduced height in GPUI.

## Reproduce

Follow the [paired study prerequisites](README.md#compare-populated-desktop-views). Run from one clean checkout. The existing GPUI visual audit embeds [sine.blue](../../../rust/fixtures/sine.blue) at build time. The reference reads it at capture time. Keep its bytes unchanged between commands. The original Phase 396 captures predate fixture digest checks. Regenerate both manifests for Phase 398 and later so the comparison can verify the image and fixture digests together.

```sh
node rust/toolchain.mjs gpui build --locked --features visual-audit --bin Blue
study=$(mktemp -d /private/tmp/blue-boundaries.XXXXXXXX)
mkdir "$study/gpui" "$study/reference" "$study/home"
revision=$(git rev-parse HEAD)
shasum -a256 rust/fixtures/sine.blue
HOME="$study/home" apps/blue/target/debug/Blue --visual-audit "$study/gpui"
scale=$(awk -F '\t' 'NR == 2 {print $7}' "$study/gpui/capture.tsv")
node rust/parity/desktop-audit/boundaries.mjs "$study/reference" "$scale"
python3 -B apps/blue/audit/compare.py "$study/gpui" "$study/reference" "$study/review.html" \
  --case boundaries --platform macOS --gpui-revision "$revision" --electron-revision "$revision"
python3 -B -m unittest discover -s apps/blue/audit
node rust/toolchain.mjs gpui build --locked --bin Blue
```

The report selects Command-1 and Command-8 from the full GPUI run. Inspect the four pairs at full image size. Chromium simulates zoom by reducing the CSS viewport and increasing raster density. At 120%, 900 × 650 becomes 750 × 542 CSS pixels. Rounding gives 900 × 650 at 1× and 1800 × 1301 at 2×. Only the latter has an extra physical row against GPUI.

## Inspection

Both implementations used 794ec0057f1c4c47f1ccf01a29624caec1be3438 with the new comparison tooling, macOS 27.0.1 arm64, dark appearance, GPUI 1× and Chromium simulated 1×. The fixture SHA-256 was `5aa4cb1bda9456faf10ad2fed085ed245d028b15e424cad378dad98fafe32f3f`. A second Chromium run produced identical PNG hashes. These prefixes identify the inspected images in the two manifests.

| Panel     | Viewport and zoom | GPUI SHA-256 prefix | Chromium SHA-256 prefix |
| --------- | ----------------- | ------------------- | ----------------------- |
| Score     | 1200 × 768, 100%  | 71777d58d9f1        | cccf9b2f7445            |
| Score     | 900 × 650, 120%   | a5ef330acb96        | 3b675d86e632            |
| Blue Live | 1200 × 768, 100%  | 366987772f7c        | 955c18e93e6b            |
| Blue Live | 900 × 650, 120%   | a68efb8dd6af        | d421247b2b03            |

**Score.** At both sizes the unselected Sine Phrase spans beats 0–2 on Layer 1. The 200-unit header scales to 240. Use Tempo stays unchecked, the muted timing labels fit, and the splitter handle remains distinct in GPUI. The larger outlined Kit checkbox leaves separate space for the disclosure. The inactive M, S, N and A controls retain quiet borders and legible glyphs. The GPUI gear replaces the Manage label to conserve header space. Electron also has a separate toolbar gear. The captures do not establish command equivalence.

**Blue Live.** Both show Live Space, Tempo 60, repeat interval 4, Repeat off, disabled triggers, no saved sets and eight empty cells. The audio-off hint fits on the wide row and wraps below the controls at 120% without obscuring the grid. Field values and enabled Repeat have stronger edges in GPUI. Disabled triggers remain subdued. The set actions and all rows fit at both sizes.

For the Tempo field, sample the left edge at zero-based (61,154) and (74,241) in GPUI, (60,55) and (72,68) in Chromium, wide then small. In both pairs GPUI uses `#6498D4` against `#16213E` on the left (5.29:1 relative luminance contrast). Chromium uses `#0F3460` on the same surface (1.27:1). The brighter GPUI outline intentionally meets the 3:1 control boundary floor. These are local samples, not a whole-screen contrast test.

The reference also rendered at simulated 2×. A matching native 2× run, native Electron shell, physical keyboard and pointer interaction, focus, enabled playback and populated Live cells remain unverified. No audio or project scripts ran. This study uses original GPL-3.0-or-later test code and existing fixtures and dependencies. No new assets or notices are required.
