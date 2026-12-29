# Verify the portable Rust launcher on Windows

## Why

The desktop check on Windows passed at `da39aa7cc`, but the filtered repeat spent 5 minutes 31 seconds compiling. The host job fetches a different set of features than the portable launcher's default graph.

## What Changes

Provision the locked Windows portable dependencies before a frozen check with the existing launcher. Collect scoped Cargo fingerprint diagnostics for the existing Windows desktop repeat. Validate the workflow and its failure handling.

## Capabilities

Tooling only. The launcher's supported commands and offline behavior remain unchanged.

## Impact

Only Windows CI gains work. Preserve both independent compiler pins, job matrices, installer scheduling, operations on other platforms and all existing test cases.
