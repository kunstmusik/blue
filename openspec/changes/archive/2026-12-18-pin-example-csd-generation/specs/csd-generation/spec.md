## ADDED Requirements

### Requirement: Per-project generation regression checks

Portable verification MUST check every bundled project path and source digest against a reviewed manifest without executing project code or changing source files. For each distinct input, original and canonical reload SHALL agree on both complete host-free CSD profiles or the exact first missing-runtime diagnostic.

#### Scenario: Offsetting coverage changes

- **WHEN** one supported project stops generating and another starts generating
- **THEN** verification identifies the changed projects even when the coverage totals are unchanged

#### Scenario: Changed output or inventory

- **WHEN** an output profile, diagnostic, source digest or set of example paths differs from the reviewed baseline
- **THEN** verification fails with the affected path and difference and leaves the baseline untouched
