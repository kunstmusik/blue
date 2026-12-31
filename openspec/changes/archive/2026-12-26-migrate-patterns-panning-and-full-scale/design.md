## Scope and ownership

Apply the 2.3.0 version gate to direct Pattern rows and the 2.1.10 gate to active global orchestra full-scale assignments. Compare Java ProjectUpgrader_2_3_0 and ProjectUpgrader_2_1_10 at 3ca3f405 with TypeScript upgrades and migrate-project-panning.ts at 09373c60a. Use the shared Csound lexical mask for block comments and strings. Unlike the older loaders, never activate a commented assignment. Reconcile old panning per field after Track conversion. Preserve missing Mixer defaults and validate current and old forms first.

## UI scope

No visible change. Use the existing XML diagnostic surface.

## Constitution and license review

Original GPL-3.0-or-later changes within Blue. Use existing project fixtures under their original terms and independent synthetic cases. Inspect issue attachments locally as data only, without incorporating third-party content or executing scripts. Preserve Principle IV. No new persistence, dependency, runtime, Node requirement, helper operations, native integration, notices, assets or packaging changes. No platform-specific behavior.

Only a whole-line active assignment is eligible. Retain lines with leading block comments unchanged, handle CR, LF and CRLF, preserve multiline comment boundaries and reject ambiguous extractions after a preprocessor directive. Do not evaluate macros.
