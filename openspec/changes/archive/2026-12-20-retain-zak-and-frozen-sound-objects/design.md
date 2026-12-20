## Context

At `29e9d6046` the common score reader rejects both type tags. The reference is `packages/blue-data/src/sound-objects/{zak-line-object,frozen-sound-object,sound-object-utilities}.ts` and `automation/line-xml.ts`. Java Blue `3ca3f4057` reads channel-keyed lines and recursively reads a frozen original. Electron adds Zak space and permits sparse frozen resources.

## Goals / Non-Goals

Preserve the supported data across project and resource reads, ordinary unrelated edits and canonical saves. Leave Zak generation, wave playback, freezing, thawing and authoring to separate changes.

## Decisions

- Extend the shared SoundObject reader. Apply the existing XML model to projects, project libraries, Blue Live, clips and individual resources. No project version migration or new persistence location is needed.
- Reuse the line point and resolution parser. Keep ordered numeric channels distinct from LineObject names. Preserve version-one relative ordinates through the canonical version-two writer.
- Own a frozen original as an optional boxed object. Reuse normal recursion, migration, library reference remapping and validation. Only the wrapper is placed. Do not expose its hidden score text for editing or run its scripts.
- Return a compilation diagnostic for participating unsupported wrappers. Silent skipping would produce incorrect audio.

## Risks / Trade-offs

Zak defaults to scale in Electron. An explicit `-1` or `NOT_SUPPORTED` makes its writer discard the repeat point and change the timing on a second save. Preserve the existing unsupported diagnostic in that case. Frozen objects are fixed by definition and accept both sentinel forms.

An invalid nested object must reject the containing input before document publication. Check unresolved and cyclic references, malformed channels and repeated identities. Keep model acceptance independent of feature and audio availability. Rolling back the change restores the previous rejection on these types.

## UI scope

No visible change. This change is limited to the portable XML boundary and unsupported generation diagnostics.

## Constitution and license review

Checked the XML, history, host isolation and parity rules before and after design. Original Rust and test cases remain in the existing GPL-3.0-or-later workspace. Preserve the Blue data MIT notice. Java is a behavior reference only. No new copied assets, dependencies or packaging changes.
