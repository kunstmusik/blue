# Inspect rendered desktop typography

On macOS, use the [desktop toolchain](../README.md) with the locked dependencies cached. From `apps/blue-gpui`, first reproduce the matrix against unmodified dependencies. Use a disposable home for the executable. Each output directory must be empty.

```sh
cargo build --frozen --features visual-audit --bin Blue
capture=$(mktemp -d /private/tmp/blue-capture.XXXXXXXX)
HOME=$(mktemp -d /private/tmp/blue-home.XXXXXXXX) target/debug/Blue --typography-audit "$capture"
wc -l "$capture/capture.tsv"
```

The [capture harness](../src/workbench/visual_audit.rs) writes 296 PNGs and a 297-line manifest including its header. The original `--visual-audit` still uses 27 routes at 100% wide and 120% small. Both commands are excluded from ordinary builds.

## Optional native paint trace

Use Python 3.12 or later with the standard library. Allow space for a cold desktop build under the system temporary directory. Run the tests on any platform. Only macOS supports the native capture.

```sh
python3 -B -m unittest discover -s audit
trace=$(mktemp -d /private/tmp/blue-paint.XXXXXXXX)
python3 -B audit/typography.py "$trace"
```

The tool verifies the SHA-256 digests of the cached `gpui` and `gpui_platform_apple` 0.3.0 archives against the reviewed values and desktop lock. Both are [Zed GPUI](https://github.com/zed-industries/gpui) components licensed under Apache-2.0. It extracts temporary copies including their notices, inserts diagnostic statements at unique anchors, then uses Cargo's local paths override, frozen resolution and a private target. Only the temporary copies change. Do not distribute this diagnostic build. Running the controlled fixture uses a disposable home. No arbitrary project or library input is accepted.

Inspect `runs.tsv` alongside `capture.tsv` and `gpui-<scenario>/<surface>.png`. Each sample comes from a synchronous redraw and records the start of an attempted font run, wrap or foreground change. No label text, glyph IDs or project content appears in the trace. The PNGs contain visible fixture text. A failed run may leave partial output. Missing, duplicate and unmatched draws fail the trace.

- `origin_in_viewport` compares the first attempted glyph origin with the logical viewport. An outside origin can still have visible glyphs. `pixel_visibility` remains unverified even for inside origins because clipping, opacity, overlays and compositing can hide text. Check the PNG for each finding.
- `zoom` is the app multiplier. `density` is the observed physical display scale. Coordinates, size and line height are logical pixels after zoom. Divide by zoom to compare [role metrics](../../../docs/typography.md).
- `left/top/width/height` describe the enclosing GPUI text layout. The inherited family, weight, size, unsnapped line and color describe the surrounding style. Styled runs may override them. Direct canvas paint has no enclosing text layout and leaves these columns empty.
- `face` and `weight` identify the shaped face by PostScript name and font-kit weight. An unavailable mapping is blank. RGBA is the run foreground before compositing. Check contrast against the actual background separately.
- `candidate` classifies measured size, weight and line height allowing half a device pixel for snapping. Inspect every review or unverified row. A valid metric pair can still be the wrong role. Use ordinary nested-label assertions for semantic expectations and rerun confirmed failures without instrumentation. Keep project-authored BSB typography outside the application catalog. Never exempt surrounding chrome.

## Route and comparison checklist

For each 1200 × 768 and 900 × 650 viewport repeat 50%, 100%, 200% and 300%. Capture both 1× and 2× when available. Record revision, theme, OS, display scale, zoom, fixture, route, state and evidence. Keep missing conditions unverified.

- Check Welcome and all 29 [registered panels](../src/workbench/registry.rs) by command or shortcut. Use the sine fixture with the phrase selected for Properties and Score Object Editor. Check Source with the CSD demo, Generated with the sine project, and Library Item empty with storage disabled.
- Check the [additional samples](../src/workbench/visual_audit/samples.rs). The converter dialog and Code Repository-style notification appear over the workbench. Capture follows a priming draw and 450 ms of simulated time for the notification. The Output pane menu is mounted in its own root. The detached Output uses the actual float command with offscreen bounds. Failed loads use malformed XML. Recovered shows the unsaved session after recovery, with a distinct layer, phrase and 120 BPM tempo. It excludes the recovery decision prompt. Both Recovered and Notification must differ from the unmodified Score by at least 32 pixels.
- ProjectMenu opens the in-window Project row at 50% and 100%. At 200% and 300% the merged menu can hide Project below the fold. The compact sample isolates the checked and unchecked Kit items. Verify the full merged menu and keyboard navigation separately.
- Compare each capture with Electron in the same state. Check clipping, weight, fallback, foreground contrast, long labels and underline alignment. Where a platform owns the menu or prompt, examine the native surface separately.
- Manually verify popup placement and submenus, hover and keyboard focus, shortcuts, tooltip and drag previews, completion details, input alignment, populated library items, permission prompts, recovery decisions, generated loading and failure states and detached native frame controls. Record the result per interaction. A capture alone cannot establish these.
- Check Linux in-window menus and missing-font fallback, Windows native rendering and macOS native menus and density separately. Mark unavailable hardware and platforms with the next check. Keep these results distinct from headless regression tests and the static source audit.
