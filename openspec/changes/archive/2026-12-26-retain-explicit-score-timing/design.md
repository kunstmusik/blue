## Scope and ownership

Trace Java AbstractLineObject and SoundObjectUtilities at 3ca3f405, the maintained Electron getBasicXML utility and its Zak and CSoundObject callers, and Rust score.rs. Distinguish implicit defaults from explicit numeric and named sentinels. Do not enable embedded CSD execution or invent scaling behavior. Require evidence of safe representation, edit and render semantics before widening Rust acceptance. Keep invalid and competing representations as errors.

Java Comment and AudioFile at the same revision always expose NOT_SUPPORTED and ignore repeat and behavior assignments. Their maintained Electron writers omit these fields. Accept only the inert historical -1 or NOT_SUPPORTED mode and absent or disabled scalar repeat marker on those two owners. Decline other modes and actual repeat positions to avoid lossy resaving. Frozen retains its existing normalization. Keep other owner-specific rules separate.

## Electron UI reference

Before implementation, the running `packages/blue-app/src/renderer/components/workbench/panels/score-object/ScoreObjectPropertiesForm.tsx` from 8cbda08c8f7c717bf850d503966748391ae34ed9 was captured with its actual styles and bundled Roboto in isolated Chromium on macOS arm64. A synthetic selected Zak line has start 0, duration 4 beats, name ZakLineObject, #666666 and no repeat point. Compare the explicit NOT_SUPPORTED sentinel against SCALE. At 400 × 600 logical pixels, display scale 2 and 100% zoom, the dark form places Name, Start Time, Subjective Duration, End Time, Color, Time Behavior, Use Repeat Point, Repeat Point and Note Processors in that order. The selector at (132, 248) is 256 × 24 with no text or selected option for the sentinel. Scale measures 256 × 26. Both have a right chevron, #0f3460 border, #1a1a2e background and Body 13/16 Regular. The pointer opens Scale, Repeat, Repeat (Classic) and None. Escape dismisses without a patch. Repeat is disabled.

Additional pre-implementation captures at 320 × 540 and simulated 50% at 240 × 300 and 300% at 960 × 900 used equivalent CSS viewports and raster scale. Compare with the same GPUI form and zoom. The empty state could be mistaken for a default. Show “Not supported” as the current read-only value, keep the existing four menu actions and prevent authoring this sentinel. No new color, font, spacing or keyboard policy. This change concerns the timing field only. Keep the rest of the inspector, dock and physical platform checks separate.

## Constitution and license review

Original implementation within each scope. GPL-3.0-or-later for Blue Rust and repository checks. MIT for Blue-owned TypeScript data code. Java and historical source are behavioral references. No copied third-party material, added assets, notices, licensing or inventory changes. No new runtime, build or packaging dependencies, Node requirements, native services or desktop helper responsibilities. Use existing parity tooling and keep raw inputs local. No new execution grants.
