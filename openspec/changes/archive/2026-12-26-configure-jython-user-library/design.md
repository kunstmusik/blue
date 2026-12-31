## Context

Electron at `383a03518` supplies the profile pythonLib in `packages/blue-app/src/main/java-runtime/java-runtime-session.ts` and `java-runtime-path.ts`. Legacy Java at `3ca3f405` uses ~/.blue/pythonLib in BlueSystem and PythonProxy. The existing Java helper resolves packaged pythonLib/blue, the optional user folder and then the parent pythonLib in JythonLibraryPath. It creates absent directories by default.

## Decisions

- Leave the personal folder empty by default. Settings checks absolute syntax. The authorized host worker checks the selected directory before helper launch, avoiding directory creation for missing choices. Errors identify the folder. A bad choice blocks initialization of that shared Java helper until the setting is corrected and the project reopened.
- Project activation captures the applied preference once, including launch and remembered grants. It neither starts Java nor grants permission. Keep the path out of XML and history. Opening another project after Apply uses the new setting. Include the configuration in Blue Live session identity to retire incompatible interpreters.
- Use the existing native path and Java Unicode RPC boundary across macOS, Windows and Linux. Keep cancellation checks before filesystem work and launch. Retain helper search order, including packaged top-level modules before personal modules. This trusted code setting does not isolate scripts from filesystem changes between validation and import.

## Electron UI reference

Electron has no equivalent editable folder. Reference `packages/blue-app/src/renderer/components/settings/SettingsField.tsx` at `383a03518` and the existing Scripts capture observations at `fff17d9bf` in desktop-workbench evidence (dark, 100% zoom, settings without a project, GPUI 1300 × 975). Use the same heading, muted help and focusable Body input as Java Helper before Allowed Projects. Use a 30-unit height and 10-unit padding with the existing full-width GPUI layout for long paths. No icon or disabled state. Check matched macOS captures and display scale during delivery.

## Constitution and license review

Original GPL-3.0-or-later Rust in GPUI and blue-host. No new runtime, build or packaging dependencies, Node use, Java changes, copied code, assets or notices. Keep host I/O and execution outside the portable model, preserving separate explicit grants.
