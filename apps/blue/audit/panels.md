# Panel controls and layout recovery

Run the [paired study](README.md#compare-populated-desktop-views) in separate empty directories for each case. Substitute `--visual-audit`, `panels.mjs` and `--case panels` for the controls, then `--restore-audit`, `restore.mjs` and `--case restore` for the rejected layout. The first case selects six panels from the larger manifest. Both harnesses must report the same [Sine](../../../rust/fixtures/sine.blue) digest as the checkout.

The reviewed builds used `d9f773064` plus the Phase 398 drivers on macOS 27.0.1 arm64, dark appearance, 1200 × 768 at 100% and 900 × 650 at 120%. GPUI used native offscreen windows at 1×. Chromium simulated the same scale. It isolated the historical Electron panels with a 310 CSS pixel right column, 245 high console and otherwise full available width or height. Compare controls relative to their panel edges. These views have different amounts of space for the contents below the toolbar.

| Case    | GPUI manifest SHA-256                                              | Chromium manifest SHA-256                                          |
| ------- | ------------------------------------------------------------------ | ------------------------------------------------------------------ |
| Panels  | `7f578c66047bb4f1b10527c156f489a986cea9f50e76e4a9e75a100f79b82ba1` | `c08e26be4ec00b79a66a17d88a30080521357d689f6ff5e5f19f37c1a9aae8df` |
| Restore | `6946d7420359b79ec3e68741f405f5f5ed45f7c8af37cf17a1dddde92fe6bdc1` | `3459f0c19c5cb22853cfd48dfe6d30c9a6ce0dcdd9779b6ff859c3066006b8eb` |

## Controls

- SoundFont shows the entire drop hint on two lines in GPUI at both sizes. The reference cuts it off with an ellipsis. Wrapping keeps the accepted file type and action visible. At 900 × 650 the bottom rail clipped the lower Presets placeholder. Reducing the empty table's top spacing from 32 to 12 units made both hints visible in the repeated capture. The [geometry test](../src/workbench/soundfont_viewer/tests.rs) checks both tables at the observed 371 × 433 dock size. Filled rows retain their original layout.
- Undo History shows an empty list and disabled Undo and Redo. Blue outlines replace the reference dark fills and gray text to match other disabled actions.
- MIDI Mapping keeps the Key and Velocity mapping selectors aligned with trailing chevrons. The extra routing control in GPUI supports target selection. No controller was connected for this study.
- The Python prompt aligns with the command placeholder. GPUI displays the ready state and a Python comment prefix for project information. The isolated reference has no interpreter host. Neither trial runs a command or establishes text entry alignment during evaluation.
- Clips shows a drawn plus beside Create Scene in both apps. The compact GPUI toolbar wraps and retains access to the Score menu. The empty view cannot establish playing or hover states.
- Orchestra shows the single Sine instrument. The GPUI header corrects the singular and replaces the text plus in Add with a drawn icon. Compare the arrangement controls only. The instrument editor selection differs.

## Layout recovery

Feed the default project layout reader a single opening brace. The GPUI harness installs a private preferences directory per viewport, checks one notification and verifies the rejected file is unchanged. The historical renderer mounts Dockview with its store and the same invalid layout. Both recover Score and Project Properties with Sine Phrase on Layer 1. Electron falls back silently. GPUI overlays the top right controls briefly to explain that the layout cannot save and direct the user to Window → Reset Windows. Both lines fit in each capture. This study excludes floating window failures, physical input and the native Electron shell.
