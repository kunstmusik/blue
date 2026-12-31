## Why

The engine can keep a running processor while a Send changes destination. The original Master-only startup checks reject a delay saved on a Subchannel.

## What Changes

- Check the retained processor’s real position and the complete startup chain receipt, including the Send and Master.
- Prove retargeting, bypass and restoration with silent audio. Exercise rejection without losing a working session.

## Capabilities

### Modified Capabilities

- `host-execution` — Admit the retained Subchannel delay at its saved site

## Impact

Host startup and delivery for the prepared shared Subchannel delay. Reuse the existing protocol. Keep UI admission and unsupported effects separate.
