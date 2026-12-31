## Why

The generation manifest establishes repeatable CSD for reviewed Electron examples. A successful generation does not establish that desktop Play starts, stops and starts again or that an edit survives into rendered audio.

## What Changes

- Add separate opt-in, headless GPUI checks for the exact reviewed mixer.blue and blueLiveMidi.blue inputs.
- Exercise the ordinary Score on disposable originals and after a typed Master fader edit, undo, redo, Save As and reopen. Measure both null capture and disk audio.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Verify desktop performance and offline output independently on reviewed projects.

## Impact

Phase 260b adds test coverage only. It changes no production behavior, example, execution grant, release default or build dependency.
