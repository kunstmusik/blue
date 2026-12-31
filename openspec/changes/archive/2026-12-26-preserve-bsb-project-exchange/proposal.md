## Why

Rust saves explicit descending envelope segments from #770 and tiny positive BSB fonts. Electron at 0c80846e2 either refuses these projects or writes an unreadable size.

## What Changes

Repair the Electron data reader and writer for these two inputs. Cross-read both application saves and preserve the original warning on signed traversal. Keep other Line owners strict.

## Capabilities

### Modified Capabilities

- `project-xml` — Safe BlueSynthBuilder exchange across Rust and the maintained Electron reader.

## Impact

Phase 221 affects the shared BSB XML reader and writer, lossless widget color conversion, internal editor transfers, diagnostics and parity checks. Preserve release defaults, activation and permission boundaries.
