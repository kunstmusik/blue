## Context

Phase 230c extends the Java 3ca3f405 OpenProjectAction newer-sibling check and the Phase 230 private recovery workflow. The old check opened the original before examining its sibling. This excluded surviving backups of missing files.

## Electron UI reference

At 96437dd9d packages/blue-app/src/main/main.ts offers Blue Project with a .blue filter. Electron has no equivalent recovery prompt. The existing macOS dark Welcome screenshot comparison at 6023eadc5, 1200×768 at 100% and 900×650 at 120% on a 2× display, shows transport above centered Blue, New Project and Open a .blue Project. Keep the File and Welcome controls, Body styling, folder icon, focus order and picker guards. Extend only the ordinary open filter. Use the platform warning dialog with Cancel first and Recover second. Native controls retain OS sizing, fonts, keyboard behavior and icon. No new menu command or custom panel.

## Decisions

- Route direct backup selections through the same offer as failed Recent Projects and automatic discovery. Validate the original separately. Only absence qualifies as missing. Automatic discovery requires a newer sibling when the original exists. Direct selection accepts any timestamp.
- Use the existing Rust file locks and identity checks on a worker. Hold a shared lock through the prompt, validate the XML before offering it and check ownership of the initiating view and both paths again before opening. A rejected or stale offer leaves the existing session and files untouched.
- Open a separate dirty document. Derive the save suggestion only from the checked sibling path, never from an untrusted private snapshot header. Existing Save As publishes without replacement. Leave private lease cleanup, audio authorization, script grants and temporary CSD review independent.

- A foreground lease belongs to one project across its frames or one Welcome window. Late results cannot take over a pending save or another recovery decision. Explicitly release filesystem locks on recovery readers and temporary CSD candidates after the owner finishes. A duplicate descriptor inherited during another process launch can otherwise delay immediate rediscovery.

## Risks and verification

Advisory locks cannot compel other applications to cooperate. Recheck bytes for in-place changes. Windows, macOS and Linux share existing GPUI and rfd dialogs, native paths and regular-file guards. Simulated prompts cover ordering and rejection. Verify native filter visibility and focus separately. Reverting the routing requires no project migration.

## Constitution and license review

Original desktop Rust under GPL-3.0-or-later. Java and Electron supply behavior references only. No runtime, build or packaging dependencies, assets, notices, Node services or OS bindings change. Keep XML and history contracts, permissions and release defaults intact.
