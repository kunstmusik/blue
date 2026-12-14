import { BrowserWindow } from 'electron';
import type { WebContents } from 'electron';
import * as path from 'path';
import { pathToFileURL } from 'url';

import {
  getLiveOrchestraSnapshotForBinding,
  LIVE_ORCHESTRA_STATUS,
  type LiveOrchestraOwner,
  type LiveOrchestraStatusSnapshot,
} from '../shared/live-orchestra';
import type { TrackInstrumentEditorRequest } from '../shared/project-editor';
import {
  PROJECT_DOCUMENT_UPDATED_CHANNEL,
  type ProjectDocumentUpdatedEvent,
} from '../shared/workbench-window-contract';
import { attachEditorLayout, forgetEditorLayouts } from './window-state-manager';
interface TrackInstrumentEditorWindowState {
  window: BrowserWindow;
  request: TrackInstrumentEditorRequest;
  orchestraKey?: string;
  disposeStateHandlers: (() => void) | null;
  rootGroupId: string;
  trackId: string;
}

const trackInstrumentEditorWindows = new Map<string, TrackInstrumentEditorWindowState>();

function getWindowKey(request: TrackInstrumentEditorRequest): string {
  return `${request.track.projectSessionId}:${request.track.rootGroupId}:${request.track.trackId}`;
}

function buildTrackInstrumentEditorUrl(request: TrackInstrumentEditorRequest): string {
  const params = new URLSearchParams({
    rootGroupId: request.track.rootGroupId,
    trackId: request.track.trackId,
  });

  params.set('projectSessionId', String(request.track.projectSessionId));
  params.set('projectRevision', String(request.track.projectRevision));

  if (process.env.VITE_DEV_SERVER_URL) {
    const devBase = process.env.VITE_DEV_SERVER_URL.replace(/\/$/, '');
    return `${devBase}/track-instrument-editor.html?${params.toString()}`;
  }

  const fileUrl = pathToFileURL(
    path.join(__dirname, '..', 'renderer', 'track-instrument-editor.html'),
  );
  fileUrl.search = params.toString();
  return fileUrl.toString();
}

export interface TrackInstrumentEditorWindowOptions {
  initialZoomFactor?: number;
  orchestraKey?: string;
}

export function openTrackInstrumentEditorWindow(
  mainWindow: BrowserWindow | null,
  request: TrackInstrumentEditorRequest,
  options: TrackInstrumentEditorWindowOptions = {},
): BrowserWindow | null {
  if (!mainWindow || mainWindow.isDestroyed()) return null;

  const key = getWindowKey(request);
  const existing = trackInstrumentEditorWindows.get(key);
  if (existing && !existing.window.isDestroyed()) {
    showAndFocus(existing.window);
    return existing.window;
  }

  const editorWindow = new BrowserWindow({
    width: 1000,
    height: 760,
    backgroundColor: '#1a1a2e',
    title: 'Track Instrument Editor',
    parent: mainWindow,
    frame: true,
    modal: false,
    show: false,
    resizable: true,
    minimizable: true,
    maximizable: true,
    alwaysOnTop: true,
    webPreferences: {
      preload: path.join(__dirname, '..', 'preload', 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      devTools: true,
      ...(options.initialZoomFactor !== undefined ? { zoomFactor: options.initialZoomFactor } : {}),
    },
  });

  const disposeStateHandlers = attachEditorLayout(
    editorWindow,
    'track-instrument-editor',
    'track',
    request.track.rootGroupId,
    request.track.trackId,
    String(request.track.projectSessionId),
  );

  trackInstrumentEditorWindows.set(key, {
    window: editorWindow,
    request,
    orchestraKey: options.orchestraKey,
    disposeStateHandlers,
    rootGroupId: request.track.rootGroupId,
    trackId: request.track.trackId,
  });

  editorWindow.once('ready-to-show', () => {
    if (!editorWindow.isDestroyed()) editorWindow.show();
  });

  editorWindow.on('focus', () => {
    if (editorWindow.isDestroyed() || mainWindow.isDestroyed() || editorWindow.getParentWindow()) {
      return;
    }
    editorWindow.setParentWindow(mainWindow);
    editorWindow.setAlwaysOnTop(true);
  });

  editorWindow.on('closed', () => {
    disposeStateHandlers?.();
    if (trackInstrumentEditorWindows.get(key)?.window === editorWindow) {
      trackInstrumentEditorWindows.delete(key);
    }
  });

  void editorWindow.loadURL(buildTrackInstrumentEditorUrl(request));
  return editorWindow;
}

export function closeTrackInstrumentEditorWindow(request: TrackInstrumentEditorRequest): void {
  const key = getWindowKey(request);
  const existing = trackInstrumentEditorWindows.get(key);
  if (existing && !existing.window.isDestroyed()) existing.window.close();
  trackInstrumentEditorWindows.delete(key);
}

export function closeTrackInstrumentEditorWindowsForTrack(
  rootGroupId: string,
  trackId: string,
): void {
  forgetEditorLayouts('track', rootGroupId, trackId);
  for (const [key, state] of trackInstrumentEditorWindows.entries()) {
    if (state.rootGroupId !== rootGroupId || state.trackId !== trackId) continue;
    if (!state.window.isDestroyed()) state.window.close();
    trackInstrumentEditorWindows.delete(key);
  }
}

export function closeTrackInstrumentEditorWindowsForGroup(rootGroupId: string): void {
  forgetEditorLayouts('track', rootGroupId);
  for (const [key, state] of trackInstrumentEditorWindows.entries()) {
    if (state.rootGroupId !== rootGroupId) continue;
    if (!state.window.isDestroyed()) state.window.close();
    trackInstrumentEditorWindows.delete(key);
  }
}

export function closeTrackInstrumentEditorWindows(): void {
  forgetEditorLayouts('track');
  for (const [key, state] of trackInstrumentEditorWindows.entries()) {
    if (!state.window.isDestroyed()) state.window.close();
    trackInstrumentEditorWindows.delete(key);
  }
}

function showAndFocus(window: BrowserWindow): void {
  if (window.isMinimized()) window.restore();
  window.show();
  window.focus();
}

export function focusTrackInstrumentEditorWindow(request: TrackInstrumentEditorRequest): boolean {
  const existing = trackInstrumentEditorWindows.get(getWindowKey(request));
  if (!existing || existing.window.isDestroyed()) return false;
  showAndFocus(existing.window);
  return true;
}

export function lowerTrackInstrumentEditorWindow(
  webContents: WebContents,
  request: TrackInstrumentEditorRequest,
): boolean {
  const editor = trackInstrumentEditorWindows.get(getWindowKey(request))?.window;
  if (!editor || editor.isDestroyed() || editor.webContents !== webContents) return false;
  // A native child stays above its parent. Keep the editor visible as a top-level
  // window until it regains focus so the workbench can come forward.
  if (editor.getParentWindow()) {
    editor.setAlwaysOnTop(false);
    editor.setParentWindow(null);
  }
  return true;
}

export function isTrackInstrumentEditorWebContents(
  webContents: WebContents,
  request: TrackInstrumentEditorRequest,
): boolean {
  const state = trackInstrumentEditorWindows.get(getWindowKey(request));
  return Boolean(state && !state.window.isDestroyed() && state.window.webContents === webContents);
}

type ResolveTrackKey = (request: TrackInstrumentEditorRequest) => string | undefined;

function boundOwner(
  state: TrackInstrumentEditorWindowState,
  resolve: ResolveTrackKey,
): LiveOrchestraOwner | null {
  if (!state.orchestraKey || state.orchestraKey !== resolve(state.request)) return null;
  return { kind: 'track', key: state.orchestraKey };
}

export function trackOrchestraBinding(
  sender: WebContents,
  resolve: ResolveTrackKey,
): LiveOrchestraOwner | null {
  for (const state of trackInstrumentEditorWindows.values()) {
    if (!state.window.isDestroyed() && state.window.webContents === sender)
      return boundOwner(state, resolve);
  }
  return null;
}

export function broadcastTrackOrchestraStatus(
  snapshot: LiveOrchestraStatusSnapshot,
  resolve: ResolveTrackKey,
): void {
  for (const state of trackInstrumentEditorWindows.values()) {
    if (state.window.isDestroyed()) continue;
    const owner = boundOwner(state, resolve);
    state.window.webContents.send(
      LIVE_ORCHESTRA_STATUS,
      getLiveOrchestraSnapshotForBinding(snapshot, owner),
    );
  }
}

export function hasOpenTrackInstrumentWindows(): boolean {
  for (const state of trackInstrumentEditorWindows.values()) {
    if (!state.window.isDestroyed()) {
      return true;
    }
  }
  return false;
}

export function getOpenTrackInstrumentTargets(): Array<{
  rootGroupId: string;
  trackId: string;
}> {
  const targets: Array<{ rootGroupId: string; trackId: string }> = [];
  for (const state of trackInstrumentEditorWindows.values()) {
    if (state.window.isDestroyed()) continue;
    targets.push({ rootGroupId: state.rootGroupId, trackId: state.trackId });
  }
  return targets;
}

export function broadcastProjectDocumentUpdateToTrackInstrumentWindows(
  event: ProjectDocumentUpdatedEvent,
): void {
  const openWindows: TrackInstrumentEditorWindowState[] = [];
  for (const state of trackInstrumentEditorWindows.values()) {
    if (!state.window.isDestroyed()) {
      openWindows.push(state);
    }
  }
  if (openWindows.length === 0) {
    return;
  }

  const snapshot = event.snapshot as {
    projectUdos?: unknown;
    score?: {
      layerGroups?: Array<{
        groupId?: string;
        groupType?: string;
        layers?: Array<{ layerId?: string; [key: string]: unknown }>;
        [key: string]: unknown;
      }>;
    };
    mixer?: unknown;
    orchestra?: unknown;
    blueLive?: unknown;
  } | null;

  const isFullOrScorable =
    snapshot !== null &&
    snapshot.score !== undefined &&
    ('mixer' in snapshot ||
      'orchestra' in snapshot ||
      'blueLive' in snapshot ||
      openWindows.length >= 1);

  if (snapshot && isFullOrScorable && Array.isArray(snapshot.score?.layerGroups)) {
    const groups = snapshot.score.layerGroups;
    for (const state of openWindows) {
      const matchingGroup = groups.find(
        (candidate) => candidate.groupId === state.rootGroupId && candidate.groupType === 'track',
      );
      const matchingLayer = matchingGroup?.layers?.find(
        (candidate) => candidate.layerId === state.trackId,
      );
      const scopedEvent = {
        ...event,
        snapshot: {
          ...(snapshot.projectUdos !== undefined ? { projectUdos: snapshot.projectUdos } : {}),
          score: {
            layerGroups:
              matchingGroup && matchingLayer ? [{ ...matchingGroup, layers: [matchingLayer] }] : [],
          },
        },
      } as unknown as ProjectDocumentUpdatedEvent;
      state.window.webContents.send(PROJECT_DOCUMENT_UPDATED_CHANNEL, scopedEvent);
    }
    return;
  }

  for (const state of openWindows) {
    state.window.webContents.send(PROJECT_DOCUMENT_UPDATED_CHANNEL, event);
  }
}
