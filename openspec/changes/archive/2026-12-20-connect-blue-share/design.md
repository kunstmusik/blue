## Context

GPUI needs a Tools → Blue Share workflow that keeps catalog operations separate from project content.

## Goals / Non-Goals

Add category and latest browsing, detail preview with attribution and explicit library import. Prepare a local item for publication, sign in explicitly, confirm publication and manage owned submissions. Test failure, persistence, cancellation and unchanged project state with a controlled catalog. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/blueshare/BlueShareDialog.tsx` at `c06d9b348`. Captured the shared launcher study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. The centered dialog uses a navy header, grouped Instruments, Effects and SoundObjects tabs, Import, Export and Manage, and a close icon. The browse tree, Latest Submissions and Resource Details are divided by thin blue rules. Offline errors retain Retry and a disabled import action. Use a transient sign-in without persistent system credentials.

## Decisions

Use the same SQLite repository and reusable Blue Share service as Electron. Keep session state and networking on a helper owned by the dialog service. Use isolated test data for all remote writes. Do not automatically retry uncertain publications or removals.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust and helper integration within the existing GPL-3.0-or-later app scope. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
