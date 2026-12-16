import { describe, expect, it } from 'vite-plus/test';
import {
  isClipAudioSourceFeedback,
  isClipEligibilityRequest,
  isClipEligibilityResult,
  isClipInstanceFeedbackStatus,
  isClipPendingStopStatus,
  isClipPlaybackRequest,
  isClipPlaybackStatus,
  isClipPlaybackTimingStatus,
  isClipSceneFeedbackStatus,
  isSharedPlaybackIntent,
  type ClipEligibilityRequest,
  type ClipEligibilityResult,
  type ClipPlaybackRequest,
  type ClipPlaybackStatus,
} from './clip-playback';

describe('clip-playback shared contract validators', () => {
  it('keeps track-specific fields out of scene and transport commands', () => {
    const fence = {
      documentId: 'project',
      sessionId: 1,
      documentRevision: 2,
      generation: '3',
      runToken: '4',
      appliedRevision: '5',
    };
    const seek = { ...fence, type: 'seek', positionBeat: 4 };
    expect(isSharedPlaybackIntent(seek)).toBe(true);
    expect(isSharedPlaybackIntent({ ...seek, fromRenderStart: true })).toBe(true);
    expect(isSharedPlaybackIntent({ ...seek, fromRenderStart: 'true' })).toBe(false);
    const launch = { ...fence, type: 'launch', sceneId: 'fill' };
    expect(isSharedPlaybackIntent(launch)).toBe(true);
    expect(isSharedPlaybackIntent({ ...launch, trackId: 'bass' })).toBe(false);
    expect(isSharedPlaybackIntent({ ...fence, type: 'return-now', trackId: 'bass' })).toBe(true);
    expect(isSharedPlaybackIntent({ ...fence, type: 'set-lifetime', lifetime: 'alwaysOn' })).toBe(
      true,
    );
    expect(isSharedPlaybackIntent({ ...fence, type: 'set-lifetime', lifetime: null })).toBe(false);
  });
  const baseRequest: ClipPlaybackRequest = {
    documentId: 'doc-1',
    sessionId: 1,
    revision: 0,
    sceneId: 'scene-1',
    type: 'launch-scene',
  };

  const baseStatus: ClipPlaybackStatus = {
    documentId: null,
    sessionId: 0,
    performanceId: null,
    sequence: 0,
    playingClipIds: [],
  };

  describe('isClipEligibilityResult', () => {
    const request: ClipEligibilityRequest = {
      documentId: 'doc-1',
      sessionId: 2,
      revision: 3,
      sceneId: 'scene-1',
      clipId: 'clip-1',
    };
    const passed: ClipEligibilityResult = {
      ...request,
      mediaAnchor: 'opaque-anchor',
      status: 'passed',
      reasons: [],
      deferredChecks: ['Compile at launch.'],
    };
    const reason = {
      kind: 'track',
      status: 'blocked',
      code: 'missing-track',
      message: 'Choose an existing Track.',
      remedy: 'Move this clip.',
      sceneId: 'scene-1',
      groupId: 'group-1',
      trackId: 'track-1',
      clipId: 'clip-1',
    };
    const blocked = { ...passed, status: 'blocked', reasons: [reason] };

    it('accepts normal bin and scene results, including scoped and project reasons', () => {
      expect(isClipEligibilityResult(passed, request)).toBe(true);
      expect(isClipEligibilityResult(blocked, request)).toBe(true);
      expect(
        isClipEligibilityResult(
          {
            ...passed,
            clipId: undefined,
            mediaAnchor: null,
            status: 'outstanding',
            reasons: [
              { kind: 'project', status: 'outstanding', code: 'pending', message: 'Pending.' },
            ],
          },
          { ...request, clipId: undefined },
        ),
      ).toBe(true);
    });

    it('rejects malformed payloads, scopes, statuses, and unexpected targets', () => {
      for (const invalid of [
        null,
        { ...passed, mediaAnchor: undefined },
        { ...passed, mediaAnchor: ' ' },
        { ...passed, documentId: 'another-doc' },
        { ...passed, sessionId: -1 },
        { ...passed, revision: 4 },
        { ...passed, sceneId: 'another-scene' },
        { ...passed, clipId: undefined },
        { ...passed, status: 'ready' },
        { ...passed, reasons: [reason] },
        { ...passed, deferredChecks: [''] },
        { ...blocked, reasons: [null] },
        { ...blocked, reasons: [{ ...reason, kind: 'transport' }] },
        { ...blocked, reasons: [{ ...reason, trackId: undefined }] },
        { ...blocked, reasons: [{ ...reason, clipId: 'another-clip' }] },
        { ...blocked, reasons: [{ ...reason, code: '' }] },
        { ...blocked, reasons: [{ ...reason, message: '' }] },
        { ...blocked, reasons: [{ ...reason, remedy: 1 }] },
        { ...blocked, reasons: [{ ...reason, extra: true }] },
        { ...passed, extra: true },
      ]) {
        expect(isClipEligibilityResult(invalid, request), JSON.stringify(invalid)).toBe(false);
      }
    });
  });

  describe('isClipPlaybackRequest', () => {
    it('accepts all valid request variants including scoped stops and cancel-track-stop', () => {
      expect(isClipPlaybackRequest(baseRequest)).toBe(true);
      expect(isClipPlaybackRequest({ ...baseRequest, performanceId: null })).toBe(true);
      expect(isClipPlaybackRequest({ ...baseRequest, performanceId: 'perf-1' })).toBe(true);
      expect(isClipPlaybackRequest({ ...baseRequest, performanceId: undefined })).toBe(true);

      for (const type of ['launch-clip', 'stop-clip', 'cancel-launch'] as const) {
        expect(isClipPlaybackRequest({ ...baseRequest, type, clipId: 'clip-1' })).toBe(true);
        expect(
          isClipPlaybackRequest({
            ...baseRequest,
            type,
            clipId: 'clip-1',
            performanceId: 'perf-2',
          }),
        ).toBe(true);
      }

      expect(
        isClipPlaybackRequest({
          documentId: 'doc-1',
          sessionId: 1,
          revision: 0,
          performanceId: null,
          type: 'stop-track',
          groupId: 'group-1',
          trackId: 'track-1',
        }),
      ).toBe(true);
      expect(
        isClipPlaybackRequest({
          documentId: 'doc-1',
          sessionId: 1,
          revision: 0,
          performanceId: 'perf-1',
          type: 'stop-track',
          groupId: 'group-1',
          trackId: 'track-1',
        }),
      ).toBe(true);

      expect(
        isClipPlaybackRequest({
          documentId: 'doc-1',
          sessionId: 1,
          revision: 0,
          performanceId: null,
          type: 'stop-all',
        }),
      ).toBe(true);
      expect(
        isClipPlaybackRequest({
          documentId: 'doc-1',
          sessionId: 1,
          revision: 0,
          performanceId: 'perf-1',
          type: 'stop-all',
        }),
      ).toBe(true);

      expect(
        isClipPlaybackRequest({
          documentId: 'doc-1',
          sessionId: 1,
          revision: 0,
          performanceId: 'perf-1',
          type: 'cancel-track-stop',
          groupId: 'group-1',
          trackId: 'track-1',
          instanceId: '1',
          stopRevision: '18446744073709551615',
        }),
      ).toBe(true);
    });

    it('rejects non-objects, arrays, missing fields, and extra foreign fields', () => {
      expect(isClipPlaybackRequest(null)).toBe(false);
      expect(isClipPlaybackRequest(undefined)).toBe(false);
      expect(isClipPlaybackRequest([])).toBe(false);
      expect(isClipPlaybackRequest('launch-scene')).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, clipId: 'unsolicited' })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, extra: true })).toBe(false);
      expect(
        isClipPlaybackRequest({ ...baseRequest, performanceId: 'perf-1', extra: 'nope' }),
      ).toBe(false);
      expect(
        isClipPlaybackRequest({ ...baseRequest, type: 'launch-clip', clipId: 'c1', extra: 1 }),
      ).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, type: 'launch-clip' })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, type: 'unknown' })).toBe(false);

      // Required performanceId on scoped stop / cancel-track-stop & strict key counts
      expect(
        isClipPlaybackRequest({
          documentId: 'doc-1',
          sessionId: 1,
          revision: 0,
          type: 'stop-all',
        }),
      ).toBe(false);
      expect(
        isClipPlaybackRequest({
          documentId: 'doc-1',
          sessionId: 1,
          revision: 0,
          performanceId: null,
          type: 'stop-all',
          sceneId: 'scene-1',
        }),
      ).toBe(false);
      expect(
        isClipPlaybackRequest({
          documentId: 'doc-1',
          sessionId: 1,
          revision: 0,
          performanceId: 'perf-1',
          type: 'stop-track',
          groupId: 'group-1',
          trackId: 'track-1',
          extra: 1,
        }),
      ).toBe(false);
      expect(
        isClipPlaybackRequest({
          documentId: 'doc-1',
          sessionId: 1,
          revision: 0,
          performanceId: null,
          type: 'cancel-track-stop',
          groupId: 'group-1',
          trackId: 'track-1',
          instanceId: '1',
          stopRevision: '2',
        }),
      ).toBe(false);
    });

    it('rejects empty IDs, malformed handles, non-safe integers, and invalid u64 tokens', () => {
      expect(isClipPlaybackRequest({ ...baseRequest, documentId: '' })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, documentId: '   ' })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, sceneId: '' })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, type: 'stop-clip', clipId: '' })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, performanceId: '' })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, performanceId: '   ' })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, performanceId: 42 })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, sessionId: -1 })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, sessionId: 1.5 })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, revision: NaN })).toBe(false);
      expect(isClipPlaybackRequest({ ...baseRequest, revision: Number.MAX_SAFE_INTEGER + 1 })).toBe(
        false,
      );

      const validCancel = {
        documentId: 'doc-1',
        sessionId: 1,
        revision: 0,
        performanceId: 'perf-1',
        type: 'cancel-track-stop',
        groupId: 'group-1',
        trackId: 'track-1',
        instanceId: '1',
        stopRevision: '2',
      };
      expect(isClipPlaybackRequest({ ...validCancel, instanceId: '0' })).toBe(false);
      expect(isClipPlaybackRequest({ ...validCancel, instanceId: '01' })).toBe(false);
      expect(isClipPlaybackRequest({ ...validCancel, instanceId: '-1' })).toBe(false);
      expect(isClipPlaybackRequest({ ...validCancel, instanceId: '18446744073709551616' })).toBe(
        false,
      );
      expect(isClipPlaybackRequest({ ...validCancel, stopRevision: '0' })).toBe(false);
      expect(isClipPlaybackRequest({ ...validCancel, stopRevision: 'abc' })).toBe(false);
      expect(isClipPlaybackRequest({ ...validCancel, stopRevision: '18446744073709551616' })).toBe(
        false,
      );
      expect(isClipPlaybackRequest({ ...validCancel, groupId: '' })).toBe(false);
      expect(isClipPlaybackRequest({ ...validCancel, trackId: '   ' })).toBe(false);
    });
  });

  describe('isClipPendingStopStatus & isClipPlaybackStatus', () => {
    it('accepts valid idle, preparing, running, pending-stop, silent-clock, and error snapshots', () => {
      const pendingStop = {
        groupId: 'group-1',
        trackId: 'track-1',
        clipId: 'drum',
        instanceId: '1',
        stopRevision: '2',
        quantizationLabel: '1 bar',
      };
      expect(isClipPendingStopStatus(pendingStop)).toBe(true);
      expect(isClipPendingStopStatus({ ...pendingStop, stopFrame: 96000 })).toBe(true);

      expect(isClipPlaybackStatus(baseStatus)).toBe(true);
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 2,
          performanceId: 'perf-1',
          sequence: 1,
          playingClipIds: [],
          preparing: true,
          clockRunning: false,
        }),
      ).toBe(true);
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 2,
          performanceId: 'perf-1',
          sequence: 2,
          playingClipIds: ['drum'],
          queuedClipIds: ['bass'],
          pendingStops: [pendingStop],
          timing: {
            mode: 'precise',
            sampleRate: 48000,
            observationFrame: 1024,
            observedAtMonotonicMs: 123.5,
          },
          instances: [
            {
              instanceId: '1',
              sceneId: 'scene-1',
              groupId: 'group-1',
              trackId: 'track-1',
              clipId: 'drum',
              state: 'active',
              audibleRevision: '1',
              phaseFrames: 128,
              cycleFrames: 1024,
              stopRevision: '2',
              stopFrame: 2048,
              audioSource: {
                mediaIdentity: 'a'.repeat(64),
                sourceSampleRate: 44100,
                sourceFrames: 88200,
                readerMode: 'prepared-excerpt',
                excerptStartSeconds: 0.5,
                excerptEndSeconds: 1.5,
                fileStartTime: 0.5,
                looping: true,
                reverse: false,
                preparedOutputFrames: 96000,
              },
            },
            {
              instanceId: '2',
              sceneId: 'scene-2',
              groupId: 'group-1',
              trackId: 'track-2',
              clipId: 'bass',
              state: 'queued',
            },
          ],
          sceneFeedback: {
            mode: 'single',
            contributingSceneIds: ['scene-1'],
          },
          preparing: false,
          clockRunning: true,
        }),
      ).toBe(true);
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 2,
          performanceId: 'perf-1',
          sequence: 3,
          playingClipIds: [],
          clockRunning: true,
          preparing: false,
        }),
      ).toBe(true);
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 2,
          performanceId: null,
          sequence: 4,
          playingClipIds: [],
          error: 'Audio engine stopped.',
        }),
      ).toBe(true);
    });

    it('rejects malformed fields, missing required fields, and extra fields', () => {
      expect(isClipPendingStopStatus(null)).toBe(false);
      expect(
        isClipPendingStopStatus({
          groupId: 'g1',
          trackId: 't1',
          clipId: 'c1',
          instanceId: '0',
          stopRevision: '2',
          quantizationLabel: '1 bar',
        }),
      ).toBe(false);
      expect(
        isClipPendingStopStatus({
          groupId: 'g1',
          trackId: 't1',
          clipId: 'c1',
          instanceId: '1',
          stopRevision: '2',
          quantizationLabel: '1 bar',
          stopFrame: -1,
        }),
      ).toBe(false);
      expect(
        isClipPendingStopStatus({
          groupId: 'g1',
          trackId: 't1',
          clipId: 'c1',
          instanceId: '1',
          stopRevision: '2',
          quantizationLabel: '1 bar',
          extra: true,
        }),
      ).toBe(false);

      expect(isClipPlaybackStatus(null)).toBe(false);
      expect(isClipPlaybackStatus([])).toBe(false);
      expect(isClipPlaybackStatus({ documentId: null, sequence: 0, playingClipIds: [] })).toBe(
        false,
      );
      expect(isClipPlaybackStatus({ ...baseStatus, extra: 'unexpected' })).toBe(false);
      expect(
        isClipPlaybackStatus({
          ...baseStatus,
          documentId: 'doc-1',
          performanceId: 'perf-1',
          extra: 1,
        }),
      ).toBe(false);
      expect(isClipPlaybackStatus({ ...baseStatus, sessionId: -1 })).toBe(false);
      expect(isClipPlaybackStatus({ ...baseStatus, sequence: 1.25 })).toBe(false);
      expect(isClipPlaybackStatus({ ...baseStatus, documentId: '' })).toBe(false);
      expect(isClipPlaybackStatus({ ...baseStatus, documentId: 'doc-1', performanceId: '' })).toBe(
        false,
      );
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 1,
          performanceId: 'perf-1',
          sequence: 1,
          playingClipIds: [''],
        }),
      ).toBe(false);
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 1,
          performanceId: 'perf-1',
          sequence: 1,
          playingClipIds: [],
          queuedClipIds: ['   '],
        }),
      ).toBe(false);
      expect(
        isClipPlaybackStatus({
          ...baseStatus,
          error: '   ',
        }),
      ).toBe(false);
      expect(
        isClipPlaybackStatus({
          ...baseStatus,
          preparing: 'yes',
        }),
      ).toBe(false);
    });

    it('rejects stale or contradictory performance handle states', () => {
      // Dangling handle when no document is active
      expect(
        isClipPlaybackStatus({
          documentId: null,
          sessionId: 1,
          performanceId: 'perf-stale',
          sequence: 1,
          playingClipIds: [],
        }),
      ).toBe(false);
      // Active clips, pendingStops, or running/preparing flags without an owning performance handle
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 1,
          performanceId: null,
          sequence: 1,
          playingClipIds: ['drum'],
        }),
      ).toBe(false);
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 1,
          performanceId: null,
          sequence: 1,
          playingClipIds: [],
          queuedClipIds: ['bass'],
        }),
      ).toBe(false);
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 1,
          performanceId: null,
          sequence: 1,
          playingClipIds: [],
          pendingStops: [
            {
              groupId: 'g1',
              trackId: 't1',
              clipId: 'c1',
              instanceId: '1',
              stopRevision: '2',
              quantizationLabel: '1 bar',
            },
          ],
        }),
      ).toBe(false);
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 1,
          performanceId: null,
          sequence: 1,
          playingClipIds: [],
          preparing: true,
        }),
      ).toBe(false);
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 1,
          performanceId: null,
          sequence: 1,
          playingClipIds: [],
          clockRunning: true,
        }),
      ).toBe(false);
      // Contradictory preparing + clockRunning
      expect(
        isClipPlaybackStatus({
          documentId: 'doc-1',
          sessionId: 1,
          performanceId: 'perf-1',
          sequence: 1,
          playingClipIds: [],
          preparing: true,
          clockRunning: true,
        }),
      ).toBe(false);

      // Invalid timing / instances / audioSource / sceneFeedback payloads
      expect(
        isClipPlaybackTimingStatus({
          mode: 'precise',
          sampleRate: 0,
          observationFrame: 0,
          observedAtMonotonicMs: 1,
        }),
      ).toBe(false);
      expect(
        isClipPlaybackTimingStatus({
          mode: 'stale',
          sampleRate: 48000,
          observationFrame: 64,
          observedAtMonotonicMs: 10,
          reason: '   ',
        }),
      ).toBe(false);
      expect(
        isClipAudioSourceFeedback({
          mediaIdentity: 'id',
          sourceSampleRate: 44100,
          sourceFrames: 44100,
          readerMode: 'direct-excerpt',
          excerptStartSeconds: 2,
          excerptEndSeconds: 1,
          fileStartTime: 0,
          looping: false,
          reverse: false,
        }),
      ).toBe(false);
      expect(
        isClipInstanceFeedbackStatus({
          instanceId: '1',
          sceneId: 's1',
          groupId: 'g1',
          trackId: 't1',
          clipId: 'c1',
          state: 'queued',
          phaseFrames: 10,
        }),
      ).toBe(false);
      expect(
        isClipInstanceFeedbackStatus({
          instanceId: '1',
          sceneId: 's1',
          groupId: 'g1',
          trackId: 't1',
          clipId: 'c1',
          state: 'active',
          phaseFrames: 1024,
          cycleFrames: 1024,
        }),
      ).toBe(false);
      expect(
        isClipSceneFeedbackStatus({
          mode: 'mixed',
          contributingSceneIds: ['s1'],
        }),
      ).toBe(false);
      expect(
        isClipSceneFeedbackStatus({
          mode: 'mixed',
          contributingSceneIds: ['s1', 's1'],
        }),
      ).toBe(false);
    });
  });

  describe('isClipEligibilityRequest', () => {
    const baseEligibility: ClipEligibilityRequest = {
      documentId: 'doc-1',
      sessionId: 1,
      revision: 0,
      sceneId: 'scene-1',
    };

    it('accepts valid scene and bin eligibility requests', () => {
      expect(isClipEligibilityRequest(baseEligibility)).toBe(true);
      expect(isClipEligibilityRequest({ ...baseEligibility, clipId: undefined })).toBe(true);
      expect(isClipEligibilityRequest({ ...baseEligibility, clipId: 'clip-1' })).toBe(true);
    });

    it('rejects malformed fields, missing required fields, and extra fields', () => {
      expect(isClipEligibilityRequest(null)).toBe(false);
      expect(isClipEligibilityRequest([])).toBe(false);
      expect(isClipEligibilityRequest({ ...baseEligibility, documentId: '' })).toBe(false);
      expect(isClipEligibilityRequest({ ...baseEligibility, sceneId: '   ' })).toBe(false);
      expect(isClipEligibilityRequest({ ...baseEligibility, sessionId: -1 })).toBe(false);
      expect(isClipEligibilityRequest({ ...baseEligibility, revision: 1.5 })).toBe(false);
      expect(isClipEligibilityRequest({ ...baseEligibility, clipId: '' })).toBe(false);
      expect(isClipEligibilityRequest({ ...baseEligibility, clipId: 123 })).toBe(false);
      expect(isClipEligibilityRequest({ ...baseEligibility, extra: true })).toBe(false);
      expect(
        isClipEligibilityRequest({ ...baseEligibility, clipId: 'clip-1', extra: 'nope' }),
      ).toBe(false);
    });
  });
});
