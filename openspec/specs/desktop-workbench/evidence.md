# Desktop fonts and app icon

## Source and ownership

Java Blue at [3ca3f4057](https://github.com/kunstmusik/blue/tree/3ca3f40579c48a023299a68130d8ab6b9e950974) registers 12 faces in [Fonts.java](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-plaf/src/main/java/blue/plaf/fonts/Fonts.java). The desktop includes the same [font files and attribution](../../../apps/blue-gpui/assets/fonts/NOTICE.txt). Their original license matches [Apache-2.0](../../../LICENSES/Apache-2.0.txt) after newline normalization. The [application icon](../../../packages/blue-app/assets/blue.icns) is the Blue artwork revised in `abe0168c7`.

The [startup code](../../../apps/blue-gpui/src/fonts.rs) registers Roboto in the process. The [macOS bundle](../../../apps/blue-gpui/macos.sh) declares `blue.icns` in `CFBundleIconFile`. Verify `Contents/Resources/blue.icns` against the source and inspect the font notice and license under `Contents/Resources/licenses/`. The native icon applies to the bundle. Windows and Linux installers are outside this change.

## BSB compatibility

Java BSBLabel, BSBGroup and BSBKnob default to plain Roboto at size 12. The [Rust widget model](../../../rust/crates/blue-data/src/project/bsb/widget.rs) owns family, size and style. Style bits 1 and 2 denote bold and italic. Preserve them and all authored families independently of host availability. The [app typography floor](../../../DESIGN.md#typography) does not apply to BSB project text.

[BSBLabel.java](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/orchestra/blueSynthBuilder/BSBLabel.java) and the [TypeScript reader](../../../packages/blue-data/src/instruments/blue-synth-builder/bsb-label.ts) derive pre-v2 label fonts from legacy text. Version 2 reads the explicit font. The [differential fixture](../../../rust/parity/project4.mjs) includes an unversioned plain label and a v2 label with a synthetic family, size 8 and style 3. Run `pnpm rust:parity --target all --fixture "BSB literal controls"` and `pnpm rust:verify` for project and standalone coverage.

An exploratory unversioned label with an explicit font surfaced a separate gap. Java and TypeScript treat it as legacy text, while Rust currently retains that explicit font. Before expanding legacy BSB support, establish an acceptance rule for conflicting sources and cover Swing HTML, entities, missing fields and save behavior at each entry point.

## Verification and future editor work

`pnpm rust:ui:test` checks that changing the proportional family preserves the UI and monospace baselines. The macOS test resolves four distinct Roboto faces and an unavailable family through GPUI's Apple text backend. It verifies authored size 6, scaled advances, raster bounds, nonempty glyphs and character hit targets at all 26 [app zoom levels](../../changes/add-app-zoom/evidence.md). Bundle checks verified the icon, license, notice and executable by byte comparison.

Before accepting a BSB editor, compare measured text with painted bounds, selection and hit targets for labels, knob captions, groups and dropdowns. Cover missing families, small sizes, bold italic, multiline text, local magnification and app zoom. Use [the Electron geometry tests](../../../packages/blue-app/src/renderer/browser/bsb-geometry.browser.test.tsx) and Java behavior as references. Font loading alone does not establish widget layout parity.

## Trusted Java playback

The [desktop command](../../../apps/blue-gpui/README.md#play-a-trusted-java-project) scopes Java to the current document. The project history owns committed editable content. Read-only playback retains the loaded document without a history. Only Play clones a snapshot for the [opt-in host](../host-execution/evidence.md#java-execution). The player tracks one generation or engine run. Stop or a committed change cancels the active request. Identity checks discard late success or failure after replay. A worker lock serializes cancellation cleanup and replay. Shutdown signals cancellation and waits within GPUI's quit budget. The JVM watches the parent independently. The foreground updates the CSD and starts audio only on a current success.

[Headless tests](../../../apps/blue-gpui/src/docking_test.rs) exercised opt-in parsing, inert load, committed content with a pending draft, stop, apply, undo, redo missing-JAR diagnostics and a read-only retry with an injected player. [Player tests](../../../apps/blue-gpui/src/engine.rs) reject a late success while a newer request is active. Offline engine checks cover the trusted fixtures separately. No audible device or physical display check was performed for this change.
