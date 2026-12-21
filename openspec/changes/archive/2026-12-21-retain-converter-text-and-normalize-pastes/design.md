## Context

A BOM can hide the first pasted row, bare carriage returns can merge rows, and closing the converter loses edited output.

## Goals / Non-Goals

Normalize pasted line endings and an initial BOM, and retain editable input and output for the lifetime of the owning workbench. Exercise copy, paste, rejection without output loss, reopen and independent project windows.

## UI scope

No visible change. Retain the current FTable Converter layout and compare the Electron textarea behavior with native editors.

## Decisions

Keep text only in the workbench. Reuse existing clipboard commands and the quoted-field parser. No project mutation or durable settings.

## Risks / Trade-offs

Multiple rows — When a paste contains a leading BOM and mixed line endings, each valid f statement is converted in order.

Error — When a row is malformed, the error refers to the correct row and the prior output remains editable.

Lifetime — When the dialog is reopened in its project, both fields retain their contents while another project remains independent.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
