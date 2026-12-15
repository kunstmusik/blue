import { expect, it } from 'vite-plus/test';
import { liveStatus } from '../../shared/blue-live-status';
import { useBlueLiveStore } from '../stores/blue-live-store';
import type { SharedPlaybackStatus } from '../../shared/clip-playback';

const parked: SharedPlaybackStatus = {
  sequence: '10',
  available: true,
  readiness: 'ready',
  desired: 'renderOnPlay',
  effective: 'renderOnPlay',
  transport: 'stopped',
  scoreParticipating: false,
  tracks: [],
  fence: {
    documentId: 'doc',
    generation: '2',
    sessionId: 1,
    documentRevision: 10,
    appliedRevision: '5',
    runToken: '0',
    trackIntents: {},
  },
};

it('projects preparation and failure without starting a Live session', () => {
  expect(liveStatus({ ...parked, readiness: 'preparing' })).toMatchObject({
    running: false,
    status: 'starting',
  });
  expect(liveStatus({ ...parked, readiness: 'failed', reason: 'Device busy' })).toMatchObject({
    running: false,
    status: 'error',
    message: 'Device busy',
  });
  expect(liveStatus({ ...parked, inputReason: 'Old engine' })).toMatchObject({
    running: false,
    message: 'Old engine',
  });
});
it('ignores a late ready status after Power off and clears busy feedback', () => {
  const store = useBlueLiveStore.getState();
  const ready = liveStatus({ ...parked, inputReady: true });
  store.setStatusFromSnapshot(ready);
  store.setTriggerBusy();
  store.setStatusFromSnapshot(liveStatus({ ...parked, sequence: '11', readiness: 'off' }));
  store.setStatusFromSnapshot(ready);
  expect(useBlueLiveStore.getState()).toMatchObject({
    running: false,
    sessionId: 2,
    trigger: { status: 'idle' },
  });
});
