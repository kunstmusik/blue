// @vitest-environment jsdom

import React from 'react';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import UndoHistoryPanel from '../components/workbench/panels/UndoHistoryPanel';
import {
  cancelScheduledProjectHistoryEntriesRefresh,
  setProjectHistoryEntries,
  setProjectHistoryProjection,
} from '../hooks/use-project-history';
import { useProjectStore } from '../stores/project-store';
import type {
  ProjectHistoryEntriesSnapshot,
  ProjectHistoryStateProjection,
} from '../../shared/project-history';

vi.mock('../lib/history-scope-router', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../lib/history-scope-router')>();
  return {
    ...actual,
    executeProjectUndo: vi.fn(async () => undefined),
    executeProjectRedo: vi.fn(async () => undefined),
  };
});

const WORKLOAD_SIZE = 100;
const BASE_TIMESTAMP = new Date(2026, 8, 11, 12, 0, 0).getTime();

interface WorkloadEntry {
  entryId: string;
  label: string;
  timestamp: number;
  afterStateId: string;
}

const WORKLOAD: WorkloadEntry[] = Array.from({ length: WORKLOAD_SIZE }, (_, i) => ({
  entryId: `e${i + 1}`,
  label: `Action ${i + 1}`,
  timestamp: BASE_TIMESTAMP + i * 1000,
  afterStateId: `s${i + 1}`,
}));

function snapshotAt(length: number, cursor: number): ProjectHistoryEntriesSnapshot {
  return {
    documentId: 'doc-1',
    revision: length,
    cursor,
    entries: WORKLOAD.slice(0, length),
  };
}

function projectionAt(
  length: number,
  cursor: number,
  revision: number,
  entries = WORKLOAD,
): ProjectHistoryStateProjection {
  return {
    canUndo: cursor > 0,
    canRedo: cursor < length,
    undoLabel: cursor > 0 ? entries[cursor - 1]!.label : null,
    redoLabel: cursor < length ? entries[cursor]!.label : null,
    cursor,
    length,
    retainedBytes: length * 8,
    savedStateId: null,
    stateId: cursor > 0 ? entries[cursor - 1]!.afterStateId : 's0',
    revision,
  };
}

function expectAppliedRows(labels: string[]) {
  const rows = Array.from(container.querySelectorAll('[role="listitem"]'));
  expect(rows.map((row) => row.textContent?.replace(/\d\d:\d\d:\d\d/, ''))).toEqual(labels);
  expect(rows.every((row) => row.getAttribute('data-history-state') === 'applied')).toBe(true);
  expect(container.querySelectorAll('[role="separator"]')).toHaveLength(0);
}

function publishCursor(cursor: number, revision: number) {
  act(() => {
    setProjectHistoryProjection(projectionAt(WORKLOAD_SIZE, cursor, revision));
    setProjectHistoryEntries(snapshotAt(WORKLOAD_SIZE, cursor));
  });
  const rows = container.querySelectorAll('[role="listitem"], [role="separator"]');
  const undone = WORKLOAD_SIZE - cursor;
  const expected = Array<string>(undone).fill('undone');
  if (undone) expected.push('separator');
  expected.push(...Array<string>(cursor).fill('applied'));
  expect(
    Array.from(rows, (row) => row.getAttribute('data-history-state') ?? row.getAttribute('role')),
  ).toEqual(expected);
}

function expectedLabels(length: number): string[] {
  return WORKLOAD.slice(0, length)
    .map((entry) => entry.label)
    .reverse();
}

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  vi.useFakeTimers();
  useProjectStore.getState().clearProject();
  useProjectStore.setState({ loaded: true, documentId: 'doc-1' });
  setProjectHistoryProjection(null);
  setProjectHistoryEntries(null);
  (window as unknown as { blueAPI: unknown }).blueAPI = {
    readProjectHistoryEntries: vi.fn(async () => null as never),
  };
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
  act(() => {
    root.render(<UndoHistoryPanel />);
  });
});

afterEach(() => {
  act(() => {
    root.unmount();
  });
  container.remove();
  cancelScheduledProjectHistoryEntriesRefresh();
  vi.useRealTimers();
  setProjectHistoryProjection(null);
  setProjectHistoryEntries(null);
  useProjectStore.getState().clearProject();
});

describe('UndoHistoryPanel 100-action workload (spec 106 SC-002)', () => {
  it('keeps labels and the divider aligned through 120 mixed actions on one mount', () => {
    let revision = 0;
    let entries: WorkloadEntry[] = [];
    function publish(cursor: number) {
      revision += 1;
      act(() => {
        setProjectHistoryProjection(projectionAt(entries.length, cursor, revision, entries));
        setProjectHistoryEntries({ documentId: 'doc-1', revision, cursor, entries });
      });
      const rows = container.querySelectorAll('[role="listitem"], [role="separator"]');
      const actual = Array.from(rows, (row) => [
        row.getAttribute('data-history-state') ?? row.getAttribute('role'),
        row.textContent?.replace(/\d\d:\d\d:\d\d/, ''),
      ]);
      const expected = entries
        .map((entry, i) => [i < cursor ? 'applied' : 'undone', entry.label])
        .reverse();
      if (cursor < entries.length)
        expected.splice(entries.length - cursor, 0, ['separator', 'Current']);
      expect(actual).toEqual(expected);
    }

    for (let cycle = 0; cycle < 20; cycle += 1) {
      const index = cycle * 3;
      entries = [...entries, WORKLOAD[index]!];
      publish(entries.length);
      entries = [...entries, WORKLOAD[index + 1]!];
      publish(entries.length);
      publish(entries.length - 1); // Undo
      publish(entries.length); // Redo
      publish(entries.length - 1); // Undo before branching
      entries = [...entries.slice(0, -1), WORKLOAD[index + 2]!];
      publish(entries.length);
    }
    expect(revision).toBe(120);
  });

  it('tracks all 100 consecutive commits in order', () => {
    // 100 commits: after each publication the list shows every entry applied,
    // most recent first, with no duplicates or reordering.
    for (let i = 1; i <= WORKLOAD_SIZE; i += 1) {
      act(() => {
        setProjectHistoryProjection(projectionAt(i, i, i));
        setProjectHistoryEntries(snapshotAt(i, i));
      });
      expectAppliedRows(expectedLabels(i));
    }
  });

  // Each case starts from the exact preceding snapshot. Check all 100 cursor
  // transitions, including the position of the divider among the muted rows.
  it.each([WORKLOAD_SIZE, WORKLOAD_SIZE / 2])(
    'undoes 50 entries starting at cursor %i',
    (start) => {
      for (let cursor = start; cursor >= start - WORKLOAD_SIZE / 2; cursor -= 1) {
        publishCursor(cursor, 2 * WORKLOAD_SIZE - cursor);
      }
    },
  );

  it('redoes half the history and discards the redo branch on a new commit', () => {
    for (let cursor = 0; cursor <= WORKLOAD_SIZE / 2; cursor += 1) {
      publishCursor(cursor, 3 * WORKLOAD_SIZE + cursor);
    }

    // A new commit at the half-way point discards the redo branch: the stack
    // becomes 51 entries (50 kept + the new one), all applied, no divider.
    const branchEntries: WorkloadEntry[] = [
      ...WORKLOAD.slice(0, WORKLOAD_SIZE / 2),
      {
        entryId: 'e-branch',
        label: 'Branched Final',
        timestamp: BASE_TIMESTAMP + WORKLOAD_SIZE * 1000,
        afterStateId: 's-branch',
      },
    ];
    const branchLength = WORKLOAD_SIZE / 2 + 1;
    act(() => {
      setProjectHistoryProjection({
        ...projectionAt(branchLength, branchLength, 4 * WORKLOAD_SIZE),
        undoLabel: 'Branched Final',
        stateId: 's-branch',
      });
      setProjectHistoryEntries({
        documentId: 'doc-1',
        revision: 4 * WORKLOAD_SIZE,
        cursor: branchLength,
        entries: branchEntries,
      });
    });

    expectAppliedRows(['Branched Final', ...expectedLabels(WORKLOAD_SIZE / 2)]);
  });
});
