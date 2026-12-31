## Scope and ownership

At 9a56ed36af packages/blue-data/src/mixer/channel.ts writes volume beside level. The historical CSD mixer applies only the level parameter or dB fallback. Java 3ca3f405 Channel has no independent XML scalar. Accept a finite numeric field from an attribute-enabled historical mixer only alongside an explicit level. The ordinary mixer continues to reject volume. Warn before retaining non-unity values in a dedicated legacyVolume leaf. The canonical form must have a level, no competing field and no ambiguity. Keep that information outside realtime controls, parameters and DSP. Verify historical writer output, XML, transfers, history, both CSD profiles, ownership and effects. Check the maintained TypeScript reader on canonical Rust saves and keep historical raw admission in Rust only. Do not change Java or promise older readers preserve the new field.

## UI scope

No visible change. Use existing load reports and history.

## Constitution and license review

Original implementation within each scope. GPL-3.0-or-later for Blue Rust and repository checks. MIT for Blue-owned TypeScript data code. Java and historical source are behavioral references. No copied third-party material, added assets, notices, licensing or inventory changes. No new runtime, build or packaging dependencies, Node requirements, native services or desktop helper responsibilities. Use existing parity tooling and keep raw inputs local. No new execution grants.
