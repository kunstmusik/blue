## Context

Explicit paths currently obscure ordinary parent and child relationships.

## Goals / Non-Goals

Preserve project files, public APIs, behavior, platform support and the independent Rust workspaces.

## Decisions

Use ordinary Rust module paths for the library conflict helper, BlueX7 diagram data and launcher refresh tests. Keep one shared host audio fixture and document its integration test path.

## Risks / Trade-offs

Preserve module visibility, test names, generated references and all diagram content. Check for references before moving files.

## UI scope

No visible change. No user interface comparison is required.

## Constitution and license review

Use only original changes within the existing Rust scope. Preserve file provenance, including notices on data derived from Electron. No dependencies, platform APIs, production Node use, permissions or packaging changes.
