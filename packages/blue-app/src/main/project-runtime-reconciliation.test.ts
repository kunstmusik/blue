import { syncCompiledRuntimeParameterNames } from './runtime-parameter-sync';
import { RuntimeScoreFixedChannels, makeRuntimeScoreCandidate } from './runtime-score-candidate';
import { readFileSync } from 'node:fs';
import * as path from 'node:path';
import { afterAll, describe, expect, it, vi } from 'vite-plus/test';
import {
  compactHistoryRuntimePatches,
  structuralRuntimeInverse,
} from './project-history-runtime-patches';
import {
  BlueData,
  CurveType,
  buildMixerRouteGraph,
  resolveMixerGateIntent,
  Channel,
  GenericInstrument,
  PianoNote,
  PianoRoll,
  PolyObject,
  TimeBehavior,
  TimeDuration,
  prepareRuntimeScore,
  readProjectXml,
} from '@blue/data';
import type {
  ProjectInputBatch,
  RuntimeScoreCandidate,
  RuntimeScoreControl,
  RuntimeScoreOwner,
} from '@blue/engine-client';
import type { ProjectDocumentPatch } from '../shared/project-editor/contract';
import {
  assignScoreObjectId,
  getMixerChannelSnapshotId,
  getRuntimeScoreSourceIdentity,
} from '../shared/project-editor/identity';
import type { ProjectRuntimeOutcome } from '../shared/project-history';
import { BlueLiveTriggerController } from './blue-live-trigger-controller';
import { EngineBridge } from './engine-bridge';
import { cleanupTempCsdSnapshots } from './render-command';
import { ProjectHistory } from './project-history';
import { ProjectPerformance } from './project-performance';
import { ProjectSession } from './project-session';
import { MockHistoryContext } from './project-history-test-support';
import { EngineSession } from './engine-session';
import { FakeChildProcess, FakeEngineClient } from './engine-session.test-support';
import {
  ProjectRuntimeReconciliation,
  applyRuntimeChannelValuesBatch,
  classifyPatchesRuntimeCapability,
  classifyPatchRuntimeCapability,
  type AcknowledgedRuntimeClient,
  type RuntimeBinding,
  type RuntimeOperationAck,
  type HistoryRuntimeWorkPatch,
  type RuntimeWorkOperation,
} from './project-runtime-reconciliation';
import {
  RuntimeScoreMixerGates,
  RuntimeScorePublisher,
  createRuntimeScoreSubmissionController,
  formatRuntimeScoreIneligibleReason,
  isRuntimeScoreProfileEnabled,
  runtimeScoreProfileReason,
} from './runtime-score-publication';

afterAll(cleanupTempCsdSnapshots);

vi.mock('electron', () => ({
  BrowserWindow: class BrowserWindow {},
  ipcMain: {},
  dialog: { showErrorBox: vi.fn() },
}));
import { MixerGatePublisher } from './mixer-mute-solo-runtime';
import {
  createTestGateCatalog,
  FakeMixerGateEngine,
  TEST_GATE_SIGNATURE,
} from './mixer-mute-solo-test-support';

function makeClient(
  overrides: Partial<AcknowledgedRuntimeClient> = {},
): AcknowledgedRuntimeClient & { applied: RuntimeWorkOperation[] } {
  const applied: RuntimeWorkOperation[] = [];
  return {
    applied,
    async applyOperation(operation) {
      applied.push(operation);
      return { status: 'applied' };
    },
    ...overrides,
  } as AcknowledgedRuntimeClient & { applied: RuntimeWorkOperation[] };
}

function mixerLevelPatch(level: number): ProjectDocumentPatch {
  return { mixer: { type: 'updateChannel', channelId: 'Master', patch: { level } } };
}

function globalOrcPatch(): ProjectDocumentPatch {
  return { globalOrc: '; restored orchestra\n' };
}

function mixerMutePatch(muted: boolean): ProjectDocumentPatch {
  return {
    mixer: { type: 'updateChannel', channelId: 'source', patch: { muted } },
  };
}

describe('Runtime capability classification (T017)', () => {
  it('publishes only real Score changes across Clips commit, replay and startup catch-up', async () => {
    const onRuntimeScoreCommit = vi.fn();
    const resolveRuntimeScoreGateChange = vi.fn();
    const coordinator = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit,
      resolveRuntimeScoreGateChange,
    });
    const clip: ProjectDocumentPatch = { clips: { type: 'createScene' } };
    const commit = (revision: number, patches: readonly ProjectDocumentPatch[]) =>
      coordinator.reconcileCommit({ documentId: 'doc-clips', revision, patches });
    await commit(2, [clip]);
    expect(coordinator.hasRuntimeCommitAfter('doc-clips', 1)).toBe(false);
    const timeline = makeClient(),
      live = makeClient();
    coordinator.registerPerformance('timeline', 1, timeline, new Map(), {
      runtimeScoreOwned: true,
    });
    coordinator.registerPerformance('blueLive', 1, live);
    await commit(3, structuralRuntimeInverse([clip]));
    await commit(4, compactHistoryRuntimePatches([clip]));
    expect(onRuntimeScoreCommit).not.toHaveBeenCalled();
    expect(timeline.applied).toEqual([]);
    expect(live.applied).toEqual([]);
    expect(resolveRuntimeScoreGateChange).not.toHaveBeenCalled();
    await commit(5, [clip, { score: { type: 'addLayerGroup', groupType: 'track' } }]);
    expect(onRuntimeScoreCommit).toHaveBeenCalledTimes(1);
    expect(coordinator.hasRuntimeCommitAfter('doc-clips', 4)).toBe(true);
    expect(coordinator.hasRuntimeCommitAfter('replacement-doc', 4)).toBe(false);
  });

  it('classifies mixer channel values as live', () => {
    expect(classifyPatchRuntimeCapability(mixerLevelPatch(0.5))).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        mixer: { type: 'updateChannel', channelId: 'Master', patch: { pan: -0.25 } },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        mixer: {
          type: 'updateChannel',
          channelId: 'Master',
          patch: { stereoPanMode: 'stereoPan' },
        },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        mixer: { type: 'updateChannel', channelId: 'Master', patch: { panWidth: 0.5 } },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        mixer: {
          type: 'updateChannel',
          channelId: 'Master',
          patch: { dualPanLeft: 0.2, dualPanRight: 0.8 },
        },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        mixer: { type: 'updateMixerPanLaw', panLawDb: -6 },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        mixer: { type: 'updateMixerPanBoost', panOffCenterBoost: true },
      }),
    ).toBe('live');
  });

  it('classifies cosmetic-only edits as no-work regardless of patch name', () => {
    expect(
      classifyPatchRuntimeCapability({
        mixer: { type: 'updateChannel', channelId: 'Master', patch: { name: 'Renamed' } },
      }),
    ).toBe('none');
    expect(
      classifyPatchRuntimeCapability({
        mixer: { type: 'renameChannelListGroup', association: 'a', name: 'Group' },
      }),
    ).toBe('none');
    expect(classifyPatchRuntimeCapability({ scratchPad: { text: 'note' } })).toBe('none');
    expect(classifyPatchRuntimeCapability({ projectProperties: { title: 'New Title' } })).toBe(
      'none',
    );
    expect(
      classifyPatchRuntimeCapability({
        score: {
          type: 'setLayerHeights',
          scopeGroupId: null,
          updates: [{ groupId: 'g1', layerIndex: 0, layerSelectionId: 'sel1', height: 66 }],
        },
      }),
    ).toBe('none');
    expect(
      classifyPatchRuntimeCapability({
        score: {
          type: 'setLayerGroupDefaultHeight',
          scopeGroupId: null,
          groupId: 'g1',
          defaultHeightIndex: 1,
        },
      }),
    ).toBe('none');
  });

  it('applies Blue Live tempo and repeat changes as live work for Blue Live only', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const timeline = makeClient();
    const blueLive = makeClient();
    reconciliation.registerPerformance('timeline', 1, timeline);
    reconciliation.registerPerformance('blueLive', 2, blueLive);

    const patch: ProjectDocumentPatch = {
      blueLive: { type: 'updateTempoRepeat', patch: { tempo: 140, repeatEnabled: true } },
    };
    expect(classifyPatchRuntimeCapability(patch)).toBe('live');

    const outcomes = await reconciliation.reconcileCommit({
      documentId: 'doc',
      revision: 3,
      patches: [patch],
    });

    expect(outcomes).toMatchObject([
      { performanceKind: 'timeline', status: 'applied' },
      { performanceKind: 'blueLive', status: 'applied', affectedOwnerIds: ['blueLive'] },
    ]);
    expect(timeline.applied).toEqual([]);
    expect(blueLive.applied).toEqual([{ kind: 'blue-live-repeat', ownerKey: 'blueLive' }]);
  });

  it('observes canonical Repeat and structural replay without a second runtime', async () => {
    const syncProjectPerformance = vi.fn();
    const reconciliation = new ProjectRuntimeReconciliation({
      onProjectPerformanceCommit: syncProjectPerformance,
    });
    const timeline = makeClient();
    reconciliation.registerPerformance('timeline', 1, timeline);
    const documentId = 'shared-performance';
    const armSetting: ProjectDocumentPatch = {
      blueLive: { type: 'updateTempoRepeat', patch: { repeatEnabled: true } },
    };
    const structuralReplay: ProjectDocumentPatch = {
      orchestra: { type: 'structuralChange' } as never,
    };
    await reconciliation.reconcileCommit({ documentId, revision: 1, patches: [armSetting] });
    await reconciliation.reconcileCommit({ documentId, revision: 2, patches: [structuralReplay] });
    expect(syncProjectPerformance.mock.calls.map(([transition]) => transition.revision)).toEqual([
      1, 2,
    ]);
    expect(timeline.applied).toEqual([]);
  });

  it('classifies compiled structure and code content as restart-required', () => {
    expect(classifyPatchRuntimeCapability(globalOrcPatch())).toBe('restart-required');
    expect(classifyPatchRuntimeCapability({ tablesText: 'f 1 0 16 2 0' })).toBe('restart-required');
    expect(
      classifyPatchRuntimeCapability({
        orchestra: { type: 'addInstrument', instrumentType: 'generic' },
      }),
    ).toBe('restart-required');
    expect(
      classifyPatchRuntimeCapability({
        mixer: { type: 'updateChannel', channelId: 'Master', patch: { outChannel: 'out2' } },
      }),
    ).toBe('restart-required');
    expect(
      classifyPatchRuntimeCapability({
        projectProperties: { sampleRate: '48000' },
      }),
    ).toBe('restart-required');
  });

  it('classifies BSB value edits as live and BSB structure edits as restart-required', () => {
    expect(
      classifyPatchRuntimeCapability({
        orchestra: {
          type: 'updateInstrument',
          assignmentId: 'a1',
          patch: { bsbWidgetValues: { w1: 0.4 } },
        },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        orchestra: {
          type: 'updateInstrument',
          assignmentId: 'a1',
          patch: {
            bsbInterface: {
              type: 'updateWidgetProperties',
              widgetId: 'xy1',
              properties: { xValue: 0.25, yValue: 0.75, selected: true, selectedIndex: 2 },
            },
          },
        },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        orchestra: {
          type: 'updateInstrument',
          assignmentId: 'a1',
          patch: {
            bsbInterface: { type: 'moveWidget', widgetId: 'w1', x: 4, y: 6 },
          },
        },
      }),
    ).toBe('restart-required');
  });

  it('classifies BlueX7 fixed values as live and post-code as restart-required', () => {
    expect(
      classifyPatchRuntimeCapability({
        orchestra: {
          type: 'updateInstrument',
          assignmentId: 'a1',
          patch: { blueX7: { type: 'setCommonField', field: 'algorithm', value: 7 } },
        },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        orchestra: {
          type: 'updateInstrument',
          assignmentId: 'a1',
          patch: { blueX7: { type: 'setCsoundPostCode', text: 'outs aout' } },
        },
      }),
    ).toBe('restart-required');
  });

  it('classifies track instrument BlueX7 voice edits as live and comments as none', () => {
    const trackRef = {
      rootGroupId: 'g1',
      trackId: 't1',
      projectSessionId: 1,
      projectRevision: 0,
    };
    expect(
      classifyPatchRuntimeCapability({
        score: {
          type: 'updateTrackInstrument',
          track: trackRef,
          patch: {
            blueX7: {
              type: 'replaceVoice',
              voice: {
                common: { algorithm: 1 } as never,
                lfo: {} as never,
                operators: [] as never,
                pitchEnvelope: [] as never,
                csoundPostCode: '',
              },
            },
          },
        },
      }),
    ).toBe('live');

    expect(
      classifyPatchRuntimeCapability({
        score: {
          type: 'updateTrackInstrument',
          track: trackRef,
          patch: { comment: 'test comment' },
        },
      }),
    ).toBe('none');

    expect(
      classifyPatchRuntimeCapability({
        score: {
          type: 'updateTrackInstrument',
          track: trackRef,
          patch: { comments: 'test comments plural' },
        },
      }),
    ).toBe('none');

    expect(
      classifyPatchRuntimeCapability({
        score: {
          type: 'updateTrackInstrument',
          track: trackRef,
          patch: { unknownProperty: 'foo' } as never,
        },
      }),
    ).toBe('restart-required');
  });

  it('classifies automation point edits as live and topology changes as restart-required', () => {
    expect(
      classifyPatchRuntimeCapability({
        score: {
          type: 'insertAutomationPoint',
          parameterId: 'param-1',
          point: { time: 4, value: 0.5 },
        },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        score: {
          type: 'assignAutomationToLayer',
          layer: { layerId: 'layer-1' },
          parameterId: 'param-1',
        },
      } as ProjectDocumentPatch),
    ).toBe('restart-required');
  });

  it('classifies effect numeric parameters as live and effect code as restart-required', () => {
    expect(
      classifyPatchRuntimeCapability({
        mixer: {
          type: 'updateEffect',
          channelId: 'Master',
          chain: 'pre',
          entryId: 'fx-1',
          patch: {
            bsbInterface: {
              type: 'updateSliderBankValue',
              widgetId: 'mix',
              sliderIndex: 0,
              value: 0.7,
            },
          },
        },
      }),
    ).toBe('live');
    expect(
      classifyPatchRuntimeCapability({
        mixer: {
          type: 'updateEffect',
          channelId: 'Master',
          chain: 'pre',
          entryId: 'fx-1',
          patch: { code: 'aout reverb ain' },
        },
      }),
    ).toBe('restart-required');
    expect(
      classifyPatchRuntimeCapability({
        mixer: {
          type: 'updateEffect',
          channelId: 'Master',
          chain: 'pre',
          entryId: 'fx-1',
          patch: { name: 'Renamed FX' },
        },
      }),
    ).toBe('none');
  });

  it('never assumes no engine work for unclassified runtime-relevant patches', () => {
    expect(
      classifyPatchRuntimeCapability({
        blueLive: { type: 'setCell', column: 1, row: 2, cell: null },
      }),
    ).toBe('restart-required');
    expect(
      classifyPatchRuntimeCapability({ midiInput: { type: 'updateKeyMapping', value: 'x' } }),
    ).toBe('restart-required');
  });

  it('aggregates batches with restart-required precedence over live work', () => {
    expect(classifyPatchesRuntimeCapability([mixerLevelPatch(0.5), globalOrcPatch()])).toBe(
      'restart-required',
    );
    expect(
      classifyPatchesRuntimeCapability([{ scratchPad: { text: 'x' } }, mixerLevelPatch(0.4)]),
    ).toBe('live');
  });
});

describe('Runtime work plans (T017)', () => {
  it('resolves channel bindings from the generation registry into immutable ops', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const client = makeClient();
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );

    const plans = reconciliation.planCommit({
      documentId: 'doc-1',
      revision: 4,
      patches: [mixerLevelPatch(0.75)],
    });

    expect(plans).toHaveLength(1);
    const plan = plans[0]!;
    expect(plan.performanceKind).toBe('timeline');
    expect(plan.generation).toBe(1);
    expect(plan.operations).toEqual([
      {
        kind: 'channel-value',
        ownerKey: 'Master',
        parameterId: 'level',
        channel: 'gkMasterLevel',
        value: 0.75,
      },
    ]);
    expect(Object.isFrozen(plan)).toBe(true);
    expect(Object.isFrozen(plan.operations)).toBe(true);
    expect(Object.isFrozen(plan.operations[0])).toBe(true);
    void reconciliation;
  });

  it('writes compiled shared fader controls while the shared scheduler owns topology and gates', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const client = makeClient();
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([
        ['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }],
        ['lead::level', { kind: 'channel', channel: 'gkLeadLevel' }],
      ]),
      { sharedScoreOwned: true },
    );
    await expect(
      reconciliation.previewChannelValue({
        ownerKey: 'lead',
        parameterId: 'level',
        value: -96,
      }),
    ).resolves.toMatchObject({ status: 'applied' });
    const plan = reconciliation.planCommit({
      documentId: 'doc-1',
      revision: 4,
      patches: [
        { mixer: { type: 'addSubChannel', name: 'Room' } },
        { mixer: { type: 'updateChannel', channelId: 'lead', patch: { muted: true } } },
        mixerLevelPatch(-18),
      ],
    });
    expect(plan).toHaveLength(1);
    expect(plan[0]!.operations).toMatchObject([{ channel: 'gkMasterLevel', value: -18 }]);
    expect(plan[0]!.restartRequiredOwnerIds).toEqual([]);
  });

  it('keeps a whole BlueX7 voice on the runtime writer during shared playback', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const client = makeClient();
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([
        [
          'arrangement:1::bluex7:voice',
          {
            kind: 'automation',
            supportsCreate: true,
            supportsUpdate: true,
            supportsDelete: true,
          },
        ],
      ]),
      { sharedScoreOwned: true },
    );
    const voice = {
      common: { algorithm: 1 } as never,
      lfo: {} as never,
      operators: [] as never,
      pitchEnvelope: [] as never,
      csoundPostCode: '',
    };
    await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 4,
      patches: [
        {
          orchestra: {
            type: 'updateInstrument',
            assignmentId: '1',
            patch: { blueX7: { type: 'replaceVoice', voice } },
          },
        },
      ],
    });
    expect(client.applied).toEqual([
      {
        kind: 'automation',
        ownerKey: 'arrangement:1',
        parameterId: 'bluex7:voice',
        operation: 'update',
        payload: { voice },
      },
    ]);
  });

  it('resolves score pan law/boost and stereo pan channel bindings into operations', () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const client = makeClient();
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([
        ['mixer::panLawDb', { kind: 'channel', channel: 'gk_blue_score_pan_law' }],
        ['mixer::panOffCenterBoost', { kind: 'channel', channel: 'gk_blue_score_pan_boost' }],
        ['c1::stereoPanMode', { kind: 'channel', channel: 'gk_c1_pan_mode' }],
        ['c1::panWidth', { kind: 'channel', channel: 'gk_c1_pan_width' }],
        ['c1::dualPanLeft', { kind: 'channel', channel: 'gk_c1_dual_left' }],
        ['c1::dualPanRight', { kind: 'channel', channel: 'gk_c1_dual_right' }],
      ]),
    );

    const plans = reconciliation.planCommit({
      documentId: 'doc-1',
      revision: 1,
      patches: [
        { mixer: { type: 'updateMixerPanLaw', panLawDb: -4.5 } },
        { mixer: { type: 'updateMixerPanBoost', panOffCenterBoost: true } },
        {
          mixer: {
            type: 'updateChannel',
            channelId: 'c1',
            patch: {
              stereoPanMode: 'stereoPan',
              panWidth: 0.8,
              dualPanLeft: 0.1,
              dualPanRight: 0.9,
            },
          },
        },
      ],
    });

    expect(plans).toHaveLength(1);
    const plan = plans[0]!;
    expect(plan.operations).toEqual([
      {
        kind: 'channel-value',
        ownerKey: 'mixer',
        parameterId: 'panLawDb',
        channel: 'gk_blue_score_pan_law',
        value: -4.5,
      },
      {
        kind: 'channel-value',
        ownerKey: 'mixer',
        parameterId: 'panOffCenterBoost',
        channel: 'gk_blue_score_pan_boost',
        value: 1,
      },
      {
        kind: 'channel-value',
        ownerKey: 'c1',
        parameterId: 'stereoPanMode',
        channel: 'gk_c1_pan_mode',
        value: 1,
      },
      {
        kind: 'channel-value',
        ownerKey: 'c1',
        parameterId: 'panWidth',
        channel: 'gk_c1_pan_width',
        value: 0.8,
      },
      {
        kind: 'channel-value',
        ownerKey: 'c1',
        parameterId: 'dualPanLeft',
        channel: 'gk_c1_dual_left',
        value: 0.1,
      },
      {
        kind: 'channel-value',
        ownerKey: 'c1',
        parameterId: 'dualPanRight',
        channel: 'gk_c1_dual_right',
        value: 0.9,
      },
    ]);
  });

  it('falls back to restart-required owners when a live binding is missing', () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance('timeline', 1, makeClient(), new Map());

    const [plan] = reconciliation.planCommit({
      documentId: 'doc-1',
      revision: 4,
      patches: [mixerLevelPatch(0.75)],
    });

    expect(plan!.operations).toHaveLength(0);
    expect(plan!.restartRequiredOwnerIds).toEqual(['Master']);
  });

  it('treats missing panner bindings as future intent without restart-required when panning is disabled (T051, US3)', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const client = makeClient();
    reconciliation.registerPerformance('timeline', 1, client, new Map());

    const [plan] = reconciliation.planCommit({
      documentId: 'doc-1',
      revision: 5,
      patches: [
        { mixer: { type: 'updateMixerPanLaw', panLawDb: -6 } },
        { mixer: { type: 'updateMixerPanBoost', panOffCenterBoost: true } },
        {
          mixer: {
            type: 'updateChannel',
            channelId: 'c1',
            patch: {
              stereoPanMode: 'dualPan',
              panWidth: 0.5,
              dualPanLeft: 0.2,
              dualPanRight: 0.8,
            },
          },
        },
      ],
    });

    expect(plan!.operations).toHaveLength(0);
    expect(plan!.restartRequiredOwnerIds).toHaveLength(0);

    const outcomes = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 5,
      patches: [
        { mixer: { type: 'updateMixerPanLaw', panLawDb: -6 } },
        { mixer: { type: 'updateMixerPanBoost', panOffCenterBoost: true } },
        {
          mixer: {
            type: 'updateChannel',
            channelId: 'c1',
            patch: {
              stereoPanMode: 'dualPan',
              panWidth: 0.5,
              dualPanLeft: 0.2,
              dualPanRight: 0.8,
            },
          },
        },
      ],
    });

    expect(outcomes[0]?.status).toBe('applied');
    expect(client.applied).toHaveLength(0);
  });

  it('captures immutable payload copies for automation operations', () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance(
      'timeline',
      1,
      makeClient(),
      new Map([
        [
          'score::param-1',
          { kind: 'automation', supportsCreate: true, supportsUpdate: true, supportsDelete: true },
        ],
      ]),
    );

    const points = [{ time: 4, value: 0.5 }];
    const [plan] = reconciliation.planCommit({
      documentId: 'doc-1',
      revision: 2,
      patches: [
        {
          score: { type: 'setAutomationPoints', parameterId: 'param-1', points },
        },
      ],
    });

    points.splice(0, points.length);
    expect(plan!.operations).toEqual([
      {
        kind: 'automation',
        ownerKey: 'score',
        parameterId: 'param-1',
        operation: 'update',
        payload: { parameterId: 'param-1', points: [{ time: 4, value: 0.5 }] },
      },
    ]);
  });

  it('requires a fresh generation when mixer gate ownership changes after reorder and rename', async () => {
    let resolved = { signature: 'topology-before', values: [0] as readonly number[] };
    const client = makeClient();
    const reconciliation = new ProjectRuntimeReconciliation({
      resolveMixerGates: () => resolved,
    });
    const oldBinding = new Map([
      ['mixer-gates::gates', { kind: 'mixer-gates' as const, signature: resolved.signature }],
    ]);
    reconciliation.registerPerformance('timeline', 1, client, oldBinding);

    const first = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 1,
      patches: [mixerMutePatch(true)],
    });
    expect(first[0]?.status).toBe('applied');
    expect(client.applied).toHaveLength(1);
    expect(client.applied[0]).toEqual(
      expect.objectContaining({ kind: 'mixer-gates', expectedGeneration: 1 }),
    );

    // Reorder plus a route/name edit changes the canonical compiled ownership.
    // The still-running old CSD must not receive the new vector by ordinal.
    resolved = { signature: 'topology-after-reorder-and-rename', values: [1] };
    const stale = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 2,
      patches: [mixerMutePatch(false)],
    });
    expect(stale[0]).toEqual(
      expect.objectContaining({ status: 'restart-required', affectedOwnerIds: ['mixer-gates'] }),
    );
    expect(client.applied).toHaveLength(1);

    // Undo/redo-style continuation is live only after a fresh generation has
    // installed the replacement catalog.
    reconciliation.registerPerformance(
      'timeline',
      2,
      client,
      new Map([
        ['mixer-gates::gates', { kind: 'mixer-gates' as const, signature: resolved.signature }],
      ]),
    );
    const fresh = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 3,
      patches: [mixerMutePatch(true)],
    });
    expect(fresh[0]?.status).toBe('applied');
    expect(client.applied).toHaveLength(2);
    expect(client.applied[1]).toEqual(
      expect.objectContaining({ kind: 'mixer-gates', expectedGeneration: 2 }),
    );
  });

  it('plans BlueX7 operator and envelope edits against compiled semantic keys', () => {
    const ownerKey = 'arrangement:a1';
    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance(
      'timeline',
      1,
      makeClient(),
      new Map<string, RuntimeBinding>([
        [`${ownerKey}::bluex7:operator.2.outputLevel`, { kind: 'channel', channel: 'op2-level' }],
        [`${ownerKey}::bluex7:pitchEnvelope.1.rate`, { kind: 'channel', channel: 'pitch-rate' }],
        [`${ownerKey}::bluex7:pitchEnvelope.1.level`, { kind: 'channel', channel: 'pitch-level' }],
      ]),
    );

    const plans = reconciliation.planCommit({
      documentId: 'doc-1',
      revision: 2,
      patches: [
        {
          orchestra: {
            type: 'updateInstrument',
            assignmentId: 'a1',
            patch: {
              blueX7: {
                type: 'setOperatorField',
                operatorIndex: 1,
                field: 'outputLevel',
                value: 80,
              },
            },
          },
        },
        {
          orchestra: {
            type: 'updateInstrument',
            assignmentId: 'a1',
            patch: {
              blueX7: {
                type: 'setPitchEnvelopePoint',
                stageIndex: 0,
                point: { rate: 4, level: 5 },
              },
            },
          },
        },
      ],
    });

    expect(plans).toHaveLength(1);
    expect(plans[0]?.restartRequiredOwnerIds).toEqual([]);
    expect(plans[0]?.operations).toEqual([
      {
        kind: 'channel-value',
        ownerKey,
        parameterId: 'bluex7:operator.2.outputLevel',
        channel: 'op2-level',
        value: 80,
      },
      {
        kind: 'channel-value',
        ownerKey,
        parameterId: 'bluex7:pitchEnvelope.1.rate',
        channel: 'pitch-rate',
        value: 4,
      },
      {
        kind: 'channel-value',
        ownerKey,
        parameterId: 'bluex7:pitchEnvelope.1.level',
        channel: 'pitch-level',
        value: 5,
      },
    ]);
  });
});

describe('Per-performance ordered queues and outcomes (T017)', () => {
  it('applies live work per active performance and publishes applied outcomes', async () => {
    const outcomes: ProjectRuntimeOutcome[] = [];
    const reconciliation = new ProjectRuntimeReconciliation({
      onOutcome: (outcome) => outcomes.push(outcome),
    });
    const timeline = makeClient();
    const blueLive = makeClient();
    const bindings = new Map<string, RuntimeBinding>([
      ['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }],
    ]);
    reconciliation.registerPerformance('timeline', 1, timeline, new Map(bindings));
    reconciliation.registerPerformance('blueLive', 3, blueLive, new Map(bindings));

    const result = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 5,
      patches: [mixerLevelPatch(0.6)],
    });

    expect(result).toHaveLength(2);
    expect(result.every((o) => o.status === 'applied' && o.appliedRevision === 5)).toBe(true);
    expect(timeline.applied).toHaveLength(1);
    expect(blueLive.applied).toHaveLength(1);
    expect(outcomes.filter((o) => o.status === 'pending')).toHaveLength(2);
    expect(outcomes.filter((o) => o.status === 'applied')).toHaveLength(2);
  });

  it('executes each performance queue strictly in order', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const applied: string[] = [];
    const client = makeClient({
      async applyOperation(operation) {
        applied.push('parameterId' in operation ? operation.parameterId : operation.kind);
        return { status: 'applied' };
      },
    });
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([
        ['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }],
        ['Master::volume', { kind: 'channel', channel: 'gkMasterVolume' }],
      ]),
    );

    const first = reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 1,
      patches: [mixerLevelPatch(0.2)],
    });
    const second = reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 2,
      patches: [{ mixer: { type: 'updateChannel', channelId: 'Master', patch: { volume: 0.8 } } }],
    });

    await Promise.all([first, second]);
    expect(applied).toEqual(['level', 'volume']);
  });

  it('reports failed outcomes for negative acknowledgements and transport exceptions', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const rejecting = makeClient({
      async applyOperation() {
        return { status: 'rejected', message: 'Engine rejected parameter assignment' };
      },
    });
    const throwing = makeClient({
      async applyOperation() {
        throw new Error('transport closed');
      },
    });
    reconciliation.registerPerformance(
      'timeline',
      1,
      rejecting,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );
    reconciliation.registerPerformance(
      'blueLive',
      1,
      throwing,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );

    const result = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 6,
      patches: [mixerLevelPatch(0.9)],
    });

    const statuses = result.map((o) => o.status);
    expect(statuses).toContain('failed');
    expect(result.filter((o) => o.status === 'failed').map((o) => o.message)).toEqual(
      expect.arrayContaining(['Engine rejected parameter assignment', 'transport closed']),
    );
  });

  it('produces restart-required outcomes without engine writes for compiled content', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const client = makeClient();
    reconciliation.registerPerformance('timeline', 1, client);

    const result = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 7,
      patches: [globalOrcPatch()],
    });

    expect(result).toHaveLength(1);
    expect(result[0]!.status).toBe('restart-required');
    expect(client.applied).toHaveLength(0);
  });

  it('emits no outcomes for stopped performances and never writes to them', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    const client = makeClient();

    const result = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 8,
      patches: [mixerLevelPatch(0.4)],
    });

    expect(result).toHaveLength(0);
    expect(client.applied).toHaveLength(0);
    void reconciliation;
  });

  it('applies preset plan operations without routing nested writes through the queue', async () => {
    const reconciliation = new ProjectRuntimeReconciliation({ operationTimeoutMs: 300 });
    const client = makeClient();
    reconciliation.registerPerformance('timeline', 1, client);

    const result = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 3,
      patches: [
        {
          orchestra: {
            type: 'updateInstrument',
            assignmentId: '1',
            patch: { bsbInterface: { type: 'applyPreset', presetUniqueId: 'preset-1' } },
          },
        },
      ],
    });

    expect(result).toHaveLength(1);
    expect(result[0]!.status).toBe('applied');
    expect(client.applied).toEqual([
      { kind: 'preset', ownerKey: 'arrangement:1', presetUniqueId: 'preset-1' },
    ]);
  });

  it.each(['timeline', 'blueLive'] as const)(
    'serializes concurrent %s previews behind a plan and before replay',
    async (performanceKind) => {
      const applied: RuntimeWorkOperation[] = [];
      let planStarted = false;
      let previewStarted = false;
      let releasePlan!: (ack: RuntimeOperationAck) => void;
      let releasePreview!: (ack: RuntimeOperationAck) => void;
      const client = makeClient({
        async applyOperation(operation) {
          applied.push(operation);
          if (operation.kind !== 'channel-value') return { status: 'applied' };
          if (operation.value === 0.1) {
            planStarted = true;
            return new Promise<RuntimeOperationAck>((resolve) => {
              releasePlan = resolve;
            });
          }
          if (operation.value === 0.2) {
            previewStarted = true;
            return new Promise<RuntimeOperationAck>((resolve) => {
              releasePreview = resolve;
            });
          }
          return { status: 'applied' };
        },
      });
      const reconciliation = new ProjectRuntimeReconciliation({ operationTimeoutMs: 0 });
      reconciliation.registerPerformance(
        performanceKind,
        1,
        client,
        new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
      );

      const planPromise = reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 1,
        patches: [mixerLevelPatch(0.1)],
      });
      await vi.waitFor(() => expect(planStarted).toBe(true));

      const previewPromise = reconciliation.previewChannelValue({
        ownerKey: 'Master',
        parameterId: 'level',
        value: 0.2,
      });
      let drained = false;
      const drainPromise = reconciliation.drainPreviews().then(() => {
        drained = true;
      });

      await Promise.resolve();
      expect(previewStarted).toBe(false);
      expect(drained).toBe(false);

      releasePlan({ status: 'applied' });
      await planPromise;
      await vi.waitFor(() => expect(previewStarted).toBe(true));

      // Replay is submitted while the preview is still in flight. It must
      // remain behind that preview, and drain must not resolve early.
      const replayPromise = reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 2,
        patches: [mixerLevelPatch(0.3)],
      });
      await Promise.resolve();
      expect(drained).toBe(false);
      expect(applied.filter((operation) => operation.kind === 'channel-value')).toHaveLength(2);

      releasePreview({ status: 'applied' });
      await previewPromise;
      await drainPromise;
      await replayPromise;

      expect(
        applied
          .filter(
            (operation): operation is Extract<RuntimeWorkOperation, { kind: 'channel-value' }> =>
              operation.kind === 'channel-value',
          )
          .map((operation) => operation.value),
      ).toEqual([0.1, 0.2, 0.3]);
    },
  );

  it('publishes restart-required outcomes for plans skipped while fenced', async () => {
    const outcomes: ProjectRuntimeOutcome[] = [];
    const reconciliation = new ProjectRuntimeReconciliation({
      operationTimeoutMs: 30,
      onOutcome: (outcome) => outcomes.push(outcome),
    });
    let first = true;
    const client = makeClient({
      applyOperation() {
        if (first) {
          first = false;
          // Never settles: the watchdog times this operation out and fences
          // the performance.
          return new Promise<RuntimeOperationAck>(() => undefined);
        }
        return Promise.resolve({ status: 'applied' as const });
      },
    });
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );

    const timedOut = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 1,
      patches: [mixerLevelPatch(0.5)],
    });
    expect(timedOut.map((o) => o.status)).toEqual(['failed']);

    const skipped = await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 2,
      patches: [mixerLevelPatch(0.7)],
    });
    expect(skipped).toHaveLength(0);
    expect(outcomes.some((o) => o.status === 'restart-required')).toBe(true);
    expect(reconciliation.getOutcome('timeline')).toEqual(
      expect.objectContaining({ status: 'restart-required' }),
    );
  });

  it('keeps no-work commits from clearing existing outcome state', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance('timeline', 1, makeClient());

    await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 1,
      patches: [globalOrcPatch()],
    });
    expect(reconciliation.getAggregateStatus()).toBe('restart-required');

    await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 2,
      patches: [{ scratchPad: { text: 'note' } }],
    });
    expect(reconciliation.getAggregateStatus()).toBe('restart-required');
    expect(reconciliation.getOutcome('timeline')).toEqual(
      expect.objectContaining({
        status: 'restart-required',
        desiredRevision: 1,
      }),
    );
  });

  it('keeps failed live work unresolved across a later no-work commit', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance(
      'timeline',
      1,
      makeClient({
        async applyOperation() {
          return { status: 'rejected', message: 'live update rejected' };
        },
      }),
      new Map([['Master::level', { kind: 'channel', channel: 'master-level' }]]),
    );

    await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 1,
      patches: [mixerLevelPatch(0.4)],
    });
    expect(reconciliation.getOutcome('timeline')).toEqual(
      expect.objectContaining({ status: 'failed', desiredRevision: 1 }),
    );

    await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 2,
      patches: [{ projectProperties: { title: 'Cosmetic title' } }],
    });
    expect(reconciliation.getOutcome('timeline')).toEqual(
      expect.objectContaining({ status: 'failed', desiredRevision: 1 }),
    );
  });

  it('aggregates statuses with failed > restart-required > pending > applied precedence', async () => {
    const deferredAcks: Array<(ack: RuntimeOperationAck) => void> = [];
    const gated = (): AcknowledgedRuntimeClient =>
      makeClient({
        applyOperation(operation) {
          void operation;
          return new Promise<RuntimeOperationAck>((resolve) => {
            deferredAcks.push(resolve);
          });
        },
      });
    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance(
      'timeline',
      1,
      gated(),
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );
    reconciliation.registerPerformance(
      'blueLive',
      1,
      gated(),
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );

    const commit = reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 9,
      patches: [mixerLevelPatch(0.5)],
    });
    await vi.waitFor(() => expect(deferredAcks).toHaveLength(2));

    // Both plans in flight: pending outranks applied-baseline absence.
    expect(reconciliation.getAggregateStatus()).toBe('pending');

    // Timeline rejects while Blue Live is still pending: failed wins.
    deferredAcks[0]!({ status: 'rejected', message: 'rejected' });
    await vi.waitFor(() => expect(reconciliation.getAggregateStatus()).toBe('failed'));

    // Blue Live applies afterwards: the failure still dominates the aggregate.
    deferredAcks[1]!({ status: 'applied' });
    await commit;
    expect(reconciliation.getAggregateStatus()).toBe('failed');

    // A later fully applied commit replaces the per-performance outcomes.
    reconciliation.registerPerformance(
      'timeline',
      2,
      makeClient(),
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );
    reconciliation.registerPerformance(
      'blueLive',
      2,
      makeClient(),
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );
    await reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 10,
      patches: [mixerLevelPatch(0.7)],
    });
    expect(reconciliation.getAggregateStatus()).toBe('applied');
  });
});

describe('Generation-scoped fencing (T017)', () => {
  it('discards obsolete pending work when a new generation registers', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    let releaseAck: ((ack: RuntimeOperationAck) => void) | null = null;
    const oldClient = makeClient({
      applyOperation(operation) {
        void operation;
        return new Promise<RuntimeOperationAck>((resolve) => {
          releaseAck = resolve;
        });
      },
    });
    reconciliation.registerPerformance(
      'timeline',
      1,
      oldClient,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );

    const commit = reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 10,
      patches: [mixerLevelPatch(0.5)],
    });
    await vi.waitFor(() => expect(releaseAck).not.toBeNull());

    // New performance generation replaces the old one; the in-flight plan is obsolete.
    const newClient = makeClient();
    reconciliation.registerPerformance(
      'timeline',
      2,
      newClient,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );
    releaseAck!({ status: 'applied' });

    const result = await commit;
    expect(result).toHaveLength(0);
    expect(reconciliation.getOutcome('timeline')).toBeNull();
  });

  it.each(['timeline', 'blueLive'] as const)(
    'does not let delayed mixer gate work write a replacement or report applied for %s',
    async (performanceKind) => {
      const oldEngine = new FakeMixerGateEngine();
      const newEngine = new FakeMixerGateEngine();
      let releaseStage!: () => void;
      let stageStarted!: () => void;
      const stageReady = new Promise<void>((resolve) => {
        stageStarted = resolve;
      });
      const stageRelease = new Promise<void>((resolve) => {
        releaseStage = resolve;
      });
      const oldIO = {
        setChannels: async (entries: readonly { name: string; value: number }[]) => {
          stageStarted();
          await stageRelease;
          return oldEngine.setChannels(entries);
        },
        getChannels: (names: readonly string[]) => oldEngine.getChannels(names),
      };
      const oldPublisher = new MixerGatePublisher(oldIO, { observeAttempts: 1 });
      const newPublisher = new MixerGatePublisher(newEngine, { observeAttempts: 1 });
      const catalog = createTestGateCatalog(1);
      oldPublisher.setBindings(performanceKind, catalog, { generation: 1, io: oldIO });

      let gateValues: readonly number[] = [0];
      const reconciliation = new ProjectRuntimeReconciliation({
        resolveMixerGates: () => ({ signature: TEST_GATE_SIGNATURE, values: gateValues }),
      });
      const oldClient = makeClient({
        async applyOperation(operation) {
          if (operation.kind !== 'mixer-gates') return { status: 'applied' };
          const result = await oldPublisher.publish(
            performanceKind,
            operation.signature,
            operation.values,
            operation.expectedGeneration,
          );
          return result.ok
            ? { status: 'applied' as const }
            : { status: 'rejected' as const, message: result.message };
        },
      });
      reconciliation.registerPerformance(
        performanceKind,
        1,
        oldClient,
        new Map([['mixer-gates::gates', { kind: 'mixer-gates', signature: TEST_GATE_SIGNATURE }]]),
      );

      const oldCommit = reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 1,
        patches: [mixerMutePatch(true)],
      });
      await stageReady;

      oldPublisher.reset(performanceKind);
      const newClient = makeClient({
        async applyOperation(operation) {
          if (operation.kind !== 'mixer-gates') return { status: 'applied' };
          const result = await newPublisher.publish(
            performanceKind,
            operation.signature,
            operation.values,
            operation.expectedGeneration,
          );
          return result.ok
            ? { status: 'applied' as const }
            : { status: 'rejected' as const, message: result.message };
        },
      });
      newPublisher.setBindings(performanceKind, catalog, { generation: 2, io: newEngine });
      reconciliation.registerPerformance(
        performanceKind,
        2,
        newClient,
        new Map([['mixer-gates::gates', { kind: 'mixer-gates', signature: TEST_GATE_SIGNATURE }]]),
      );
      releaseStage();

      expect(await oldCommit).toHaveLength(0);
      expect(newEngine.writes).toHaveLength(0);

      gateValues = [1];
      const replacementCommit = await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 2,
        patches: [mixerMutePatch(false)],
      });
      expect(replacementCommit[0]).toEqual(expect.objectContaining({ status: 'applied' }));
      expect(newEngine.writes.length).toBeGreaterThan(0);
    },
  );

  it.each(['timeline', 'blueLive'] as const)(
    'stops a queued mixer gate retry after %s replacement',
    async (performanceKind) => {
      const oldEngine = new FakeMixerGateEngine();
      const replacementEngine = new FakeMixerGateEngine();
      let firstAttempt!: () => void;
      const firstAttemptReady = new Promise<void>((resolve) => {
        firstAttempt = resolve;
      });
      let first = true;
      const oldIO = {
        setChannels: async (entries: readonly { name: string; value: number }[]) => {
          if (first) {
            first = false;
            firstAttempt();
            oldEngine.writes.push([...entries]);
            return { ok: false, message: 'engine-batch-queue-full' };
          }
          return oldEngine.setChannels(entries);
        },
        getChannels: (names: readonly string[]) => oldEngine.getChannels(names),
      };
      const publisher = new MixerGatePublisher(oldIO, {
        stageRetryDelayMs: 20,
        observeAttempts: 1,
      });
      const catalog = createTestGateCatalog(1);
      publisher.setBindings(performanceKind, catalog, { generation: 1, io: oldIO });
      const reconciliation = new ProjectRuntimeReconciliation({
        resolveMixerGates: () => ({ signature: TEST_GATE_SIGNATURE, values: [0] }),
      });
      const oldClient = makeClient({
        async applyOperation(operation) {
          if (operation.kind !== 'mixer-gates') return { status: 'applied' };
          const result = await publisher.publish(
            performanceKind,
            operation.signature,
            operation.values,
            operation.expectedGeneration,
          );
          return result.ok
            ? { status: 'applied' as const }
            : { status: 'rejected' as const, message: result.message };
        },
      });
      reconciliation.registerPerformance(
        performanceKind,
        1,
        oldClient,
        new Map([['mixer-gates::gates', { kind: 'mixer-gates', signature: TEST_GATE_SIGNATURE }]]),
      );

      const oldCommit = reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 1,
        patches: [mixerMutePatch(true)],
      });
      await firstAttemptReady;
      publisher.reset(performanceKind);
      reconciliation.registerPerformance(
        performanceKind,
        2,
        makeClient(),
        new Map([['mixer-gates::gates', { kind: 'mixer-gates', signature: TEST_GATE_SIGNATURE }]]),
      );

      expect(await oldCommit).toHaveLength(0);
      expect(oldEngine.writes).toHaveLength(1);
      expect(replacementEngine.writes).toHaveLength(0);
    },
  );

  it('rejects binding rebuilds for stale generations', () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance('blueLive', 4, makeClient());

    expect(
      reconciliation.rebuildBindings(
        'blueLive',
        3,
        new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
      ),
    ).toBe(false);
    expect(
      reconciliation.rebuildBindings(
        'blueLive',
        4,
        new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
      ),
    ).toBe(true);
  });

  describe('acknowledgement failure modes (T039, US3)', () => {
    it('fails a timed-out operation and ignores its late completion', async () => {
      vi.useFakeTimers();
      try {
        const outcomes: ProjectRuntimeOutcome[] = [];
        let lateAck: ((ack: RuntimeOperationAck) => void) | null = null;
        const client = makeClient({
          applyOperation(operation) {
            void operation;
            return new Promise<RuntimeOperationAck>((resolve) => {
              lateAck = resolve;
            });
          },
        });
        const reconciliation = new ProjectRuntimeReconciliation({
          onOutcome: (o) => outcomes.push(o),
          operationTimeoutMs: 20,
        });
        reconciliation.registerPerformance(
          'timeline',
          1,
          client,
          new Map([['Master::level', { kind: 'channel' as const, channel: 'gkMasterLevel' }]]),
        );

        const commit = reconciliation.reconcileCommit({
          documentId: 'doc-1',
          revision: 1,
          patches: [mixerLevelPatch(0.5)],
        });
        await vi.advanceTimersByTimeAsync(25);

        const result = await commit;
        expect(result).toHaveLength(1);
        expect(result[0]!.status).toBe('failed');
        expect(result[0]!.message).toContain('timed out');

        // The late engine completion must not flip the reported outcome.
        lateAck!({ status: 'applied' });
        await vi.advanceTimersByTimeAsync(10);
        expect(result[0]!.status).toBe('failed');
        expect(outcomes.filter((o) => o.status === 'applied')).toHaveLength(0);
      } finally {
        vi.useRealTimers();
      }
    });

    it.each([false, true])(
      'keeps an owned mixer timeout local through replacement (batch %s)',
      async (batch) => {
        vi.useFakeTimers();
        try {
          const body = {
            revision: 1n,
            endBeat: 4,
            tailSeconds: 0,
            tempo: [{ beat: 0, bpm: 60, linear: false }],
            events: [],
            automations: [],
            fixedChannels: [
              { name: 'gain', value: 1 },
              { name: 'width', value: 1 },
            ],
          };
          const fixed = new RuntimeScoreFixedChannels(body);
          const reconciliation = new ProjectRuntimeReconciliation({ operationTimeoutMs: 20 });
          const calls: string[] = [];
          let lateReply!: () => void;
          const slowReply = new Promise<void>((resolve) => {
            lateReply = resolve;
          });
          const apply = async (entries: readonly { name: string; value: number }[]) => {
            calls.push(...entries.map((entry) => entry.name));
            const reply = await fixed.writeLive(entries, async () => {
              if (entries[0]!.name === 'gain') await slowReply;
              return { ok: true, message: '' };
            });
            return { status: reply.ok ? ('applied' as const) : ('rejected' as const) };
          };
          let batchStillCurrent: boolean | undefined;
          reconciliation.registerPerformance(
            'timeline',
            1,
            makeClient({
              applyOperation(operation) {
                if (operation.kind !== 'channel-value')
                  throw new Error('Expected a fader operation');
                return apply([{ name: operation.channel, value: operation.value }]);
              },
              async applyChannelValues(ops, isCurrent) {
                const ack = await apply(ops.map((op) => ({ name: op.channel, value: op.value })));
                batchStillCurrent = isCurrent?.();
                return ack;
              },
            }),
            new Map(),
            { runtimeScoreOwned: true, fixedChannels: fixed },
          );
          const entries = [{ channel: 'gain', value: 0.25 }];
          if (batch) entries.push({ channel: 'width', value: 0.75 });
          const first = reconciliation.previewChannelValues({ entries });
          await vi.advanceTimersByTimeAsync(25);
          expect((await first).status).toBe('rejected');
          expect(
            (await reconciliation.previewChannelValue({ channel: 'gain', value: 1 })).status,
          ).toBe('rejected');
          expect(
            (await reconciliation.previewChannelValue({ channel: 'unrelated', value: 0.5 })).status,
          ).toBe('applied');
          expect(calls).toEqual([...entries.map((entry) => entry.channel), 'unrelated']);
          const publish = vi.fn(async () => ({ ok: true as const, appliedRevision: 2n }));
          expect(
            (await fixed.publish({ ...body, revision: 2n }, publish, async () => 'applied')).ok,
          ).toBe(false);
          expect(publish).not.toHaveBeenCalled();

          if (batch) {
            lateReply();
            await vi.advanceTimersByTimeAsync(0);
            expect(batchStillCurrent).toBe(false);
          }
          // A late confirmation belongs to the generation that issued the write.
          const replacement = makeClient();
          reconciliation.registerPerformance('timeline', 2, replacement, new Map(), {
            runtimeScoreOwned: true,
            fixedChannels: new RuntimeScoreFixedChannels(body),
          });
          expect(
            (await reconciliation.previewChannelValue({ channel: 'gain', value: 0.75 })).status,
          ).toBe('applied');
          lateReply();
          await vi.advanceTimersByTimeAsync(0);
          expect(replacement.applied).toEqual([
            expect.objectContaining({ channel: 'gain', value: 0.75 }),
          ]);
        } finally {
          vi.useRealTimers();
        }
      },
    );

    it('fences the performance queue after a timeout until a new generation registers', async () => {
      vi.useFakeTimers();
      try {
        let releaseAck: ((ack: RuntimeOperationAck) => void) | null = null;
        const client = makeClient({
          applyOperation(operation) {
            void operation;
            return new Promise<RuntimeOperationAck>((resolve) => {
              releaseAck = resolve;
            });
          },
        });
        const bindings = new Map([
          ['Master::level', { kind: 'channel' as const, channel: 'gkMasterLevel' }],
        ]);
        const reconciliation = new ProjectRuntimeReconciliation({ operationTimeoutMs: 20 });
        reconciliation.registerPerformance('timeline', 1, client, new Map(bindings));

        const first = reconciliation.reconcileCommit({
          documentId: 'doc-1',
          revision: 1,
          patches: [mixerLevelPatch(0.4)],
        });
        await vi.advanceTimersByTimeAsync(25);
        expect((await first)[0]!.status).toBe('failed');

        // While the timed-out request may still execute, later plans for the
        // same generation are discarded without writes or fake outcomes.
        const second = reconciliation.reconcileCommit({
          documentId: 'doc-1',
          revision: 2,
          patches: [mixerLevelPatch(0.6)],
        });
        await vi.advanceTimersByTimeAsync(50);
        expect(await second).toHaveLength(0);

        // A fresh generation clears the fence and accepts work again.
        const replacement = makeClient();
        reconciliation.registerPerformance('timeline', 2, replacement, new Map(bindings));
        const third = reconciliation.reconcileCommit({
          documentId: 'doc-1',
          revision: 3,
          patches: [mixerLevelPatch(0.8)],
        });
        const thirdResult = await third;
        expect(thirdResult).toHaveLength(1);
        expect(thirdResult[0]!.status).toBe('applied');
        expect(replacement.applied).toHaveLength(1);
        void releaseAck;
      } finally {
        vi.useRealTimers();
      }
    });

    it('reports partial success explicitly when a later operation in a plan fails', async () => {
      const reconciliation = new ProjectRuntimeReconciliation();
      let calls = 0;
      const client = makeClient({
        async applyOperation() {
          calls += 1;
          if (calls === 2) {
            return { status: 'rejected', message: 'Engine rejected second assignment' };
          }
          return { status: 'applied' };
        },
      });
      reconciliation.registerPerformance(
        'timeline',
        1,
        client,
        new Map([
          ['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }],
          ['Master::volume', { kind: 'channel', channel: 'gkMasterVolume' }],
          ['Master::pan', { kind: 'channel', channel: 'gkMasterPan' }],
        ]),
      );

      const result = await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 4,
        patches: [
          {
            mixer: {
              type: 'updateChannel',
              channelId: 'Master',
              patch: { level: 0.1, volume: 0.5, pan: 0.25 },
            },
          },
        ],
      });

      expect(result).toHaveLength(1);
      expect(result[0]!.status).toBe('failed');
      expect(result[0]!.message).toBe('Engine rejected second assignment');
      // Partial success: the first write landed; later writes never ran.
      expect(calls).toBe(2);
    });

    it('keeps owners awaiting restart restart-required for later scalar changes', async () => {
      const reconciliation = new ProjectRuntimeReconciliation();
      const client = makeClient();
      const bindings = new Map<string, RuntimeBinding>([
        ['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }],
        ['Other::level', { kind: 'channel', channel: 'gkOtherLevel' }],
      ]);
      reconciliation.registerPerformance('timeline', 1, client, new Map(bindings));

      // Structural edit to Master: restart-required.
      await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 1,
        patches: [
          { mixer: { type: 'updateChannel', channelId: 'Master', patch: { outChannel: 'out2' } } },
        ],
      });
      expect(reconciliation.getOutcome('timeline')!.status).toBe('restart-required');

      // Later scalar change to the SAME owner also awaits restart...
      await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 2,
        patches: [mixerLevelPatch(0.5)],
      });
      expect(reconciliation.getOutcome('timeline')!.status).toBe('restart-required');
      expect(client.applied).toHaveLength(0);

      // ...while an unaffected owner still reconciles live.
      await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 3,
        patches: [{ mixer: { type: 'updateChannel', channelId: 'Other', patch: { level: 0.7 } } }],
      });
      expect(reconciliation.getOutcome('timeline')).toEqual(
        expect.objectContaining({
          status: 'restart-required',
          desiredRevision: 3,
          affectedOwnerIds: expect.arrayContaining(['Master', 'Other']),
        }),
      );
      expect(client.applied).toHaveLength(1);
      expect(client.applied[0]!.ownerKey).toBe('Other');
    });

    it('keeps timeline and Blue Live obligations independent while unrelated work still applies', async () => {
      const timeline = makeClient();
      let failBlueLiveOnce = true;
      const blueLive = makeClient({
        async applyOperation() {
          if (failBlueLiveOnce) {
            failBlueLiveOnce = false;
            return { status: 'rejected', message: 'Blue Live gate transport failed' };
          }
          return { status: 'applied' };
        },
      });
      const bindings = new Map<string, RuntimeBinding>([
        ['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }],
        ['Other::level', { kind: 'channel', channel: 'gkOtherLevel' }],
      ]);
      const reconciliation = new ProjectRuntimeReconciliation();
      reconciliation.registerPerformance('timeline', 1, timeline, new Map(bindings));
      reconciliation.registerPerformance('blueLive', 1, blueLive, new Map(bindings));

      const results = await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 1,
        patches: [mixerLevelPatch(0.4)],
      });
      expect(results.map((outcome) => [outcome.performanceKind, outcome.status])).toEqual([
        ['timeline', 'applied'],
        ['blueLive', 'failed'],
      ]);

      const followUp = await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 2,
        patches: [{ mixer: { type: 'updateChannel', channelId: 'Other', patch: { level: 0.7 } } }],
      });
      expect(followUp.find((outcome) => outcome.performanceKind === 'timeline')).toEqual(
        expect.objectContaining({ status: 'applied', desiredRevision: 2 }),
      );
      expect(followUp.find((outcome) => outcome.performanceKind === 'blueLive')).toEqual(
        expect.objectContaining({
          status: 'failed',
          desiredRevision: 2,
          affectedOwnerIds: expect.arrayContaining(['Master', 'Other']),
        }),
      );
      expect(timeline.applied).toHaveLength(2);
      expect(blueLive.applied).toHaveLength(0);
    });

    it('clears a failed owner only after a later acknowledged operation for that owner', async () => {
      let rejectMaster = true;
      const client = makeClient({
        async applyOperation(operation) {
          if (operation.ownerKey === 'Master' && rejectMaster) {
            return { status: 'rejected', message: 'Master update failed' };
          }
          return { status: 'applied' };
        },
      });
      const reconciliation = new ProjectRuntimeReconciliation();
      reconciliation.registerPerformance(
        'timeline',
        1,
        client,
        new Map([
          ['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }],
          ['Other::level', { kind: 'channel', channel: 'gkOtherLevel' }],
        ]),
      );

      await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 1,
        patches: [mixerLevelPatch(0.4)],
      });
      rejectMaster = false;
      const unrelated = await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 2,
        patches: [{ mixer: { type: 'updateChannel', channelId: 'Other', patch: { level: 0.7 } } }],
      });
      expect(unrelated[0]).toEqual(expect.objectContaining({ status: 'failed' }));

      const recovered = await reconciliation.reconcileCommit({
        documentId: 'doc-1',
        revision: 3,
        patches: [mixerLevelPatch(0.6)],
      });
      expect(recovered[0]).toEqual(expect.objectContaining({ status: 'applied' }));
    });
  });

  it('aborts queued plans that have not started when the generation changes', async () => {
    const reconciliation = new ProjectRuntimeReconciliation();
    let releaseFirst: ((ack: RuntimeOperationAck) => void) | null = null;
    const client = makeClient({
      applyOperation(operation) {
        void operation;
        return new Promise<RuntimeOperationAck>((resolve) => {
          releaseFirst = resolve;
        });
      },
    });
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );

    const first = reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 1,
      patches: [mixerLevelPatch(0.1)],
    });
    const second = reconciliation.reconcileCommit({
      documentId: 'doc-1',
      revision: 2,
      patches: [mixerLevelPatch(0.2)],
    });
    await vi.waitFor(() => expect(releaseFirst).not.toBeNull());

    const replacement = makeClient();
    reconciliation.registerPerformance(
      'timeline',
      2,
      replacement,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );
    releaseFirst!({ status: 'applied' });

    expect(await first).toHaveLength(0);
    expect(await second).toHaveLength(0);
    expect(replacement.applied).toHaveLength(0);
  });

  it('routes preview channel values to bound channels on active performances (T043)', async () => {
    const client = makeClient();
    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );

    const ack = await reconciliation.previewChannelValue({
      ownerKey: 'Master',
      parameterId: 'level',
      value: 0.75,
      gestureId: 'gesture-1',
    });

    expect(ack.status).toBe('applied');
    expect(client.applied).toHaveLength(1);
    expect(client.applied[0]).toEqual({
      kind: 'channel-value',
      ownerKey: 'Master',
      parameterId: 'level',
      channel: 'gkMasterLevel',
      value: 0.75,
    });
  });

  it('drains a confirmed RouteControl preview with its gesture and keeps Blue Live independent', async () => {
    const timeline = makeClient();
    const blueLive = makeClient();
    let release!: () => void;
    let current!: () => boolean;
    const route = vi.fn((_key: string, _value: number, shouldSend: () => boolean) => {
      current = shouldSend;
      return new Promise<boolean>((resolve) => {
        release = () => resolve(shouldSend());
      });
    });
    const reconciliation = new ProjectRuntimeReconciliation({ previewLiveRoute: route });
    const bindings = new Map([
      ['room:send::sendLevel', { kind: 'channel' as const, channel: 'legacySendLevel' }],
    ]);
    reconciliation.registerPerformance('timeline', 1, timeline, bindings);
    reconciliation.registerPerformance('blueLive', 1, blueLive, bindings);

    const preview = reconciliation.previewChannelValue({
      ownerKey: 'room:send',
      parameterId: 'sendLevel',
      value: 0.35,
      gestureId: 'send-gesture',
    });
    await vi.waitFor(() => expect(blueLive.applied).toHaveLength(1));
    expect(route).toHaveBeenCalledWith('room:send::sendLevel', 0.35, expect.any(Function));
    expect(timeline.applied).toEqual([]);

    let drained = false;
    const cancel = reconciliation.drainPreviews('send-gesture').then(() => {
      drained = true;
    });
    expect(current()).toBe(false);
    await Promise.resolve();
    expect(drained).toBe(false);
    release();
    await cancel;
    expect(drained).toBe(true);
    await preview;
    expect(
      await reconciliation.previewChannelValue({
        ownerKey: 'room:send',
        parameterId: 'sendLevel',
        value: 0.8,
        gestureId: 'send-gesture',
      }),
    ).toMatchObject({ status: 'rejected' });
    expect(route).toHaveBeenCalledTimes(1);
  });

  it('rejects late previews for closed gestures and drains in-flight previews (T043)', async () => {
    let releasePreview: ((ack: RuntimeOperationAck) => void) | null = null;
    const client = makeClient({
      applyOperation: async (op) => {
        client.applied.push(op);
        return new Promise<RuntimeOperationAck>((resolve) => {
          releasePreview = resolve;
        });
      },
    });

    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }]]),
    );

    // In-flight preview during gesture
    const previewPromise = reconciliation.previewChannelValue({
      ownerKey: 'Master',
      parameterId: 'level',
      value: 0.4,
      gestureId: 'gesture-1',
    });

    await vi.waitFor(() => expect(releasePreview).not.toBeNull());

    // Gesture ends / drains before undo
    let drained = false;
    const drainPromise = reconciliation.drainPreviews('gesture-1').then(() => {
      drained = true;
    });

    expect(drained).toBe(false);
    expect(reconciliation.isGestureClosed('gesture-1')).toBe(true);

    // Late preview for the closed gesture is rejected immediately
    const latePreview = await reconciliation.previewChannelValue({
      ownerKey: 'Master',
      parameterId: 'level',
      value: 0.5,
      gestureId: 'gesture-1',
    });
    expect(latePreview.status).toBe('rejected');
    expect(latePreview.message).toContain('closed');

    // Releasing in-flight preview completes drain
    releasePreview!({ status: 'applied' });
    await previewPromise;
    await drainPromise;
    expect(drained).toBe(true);
  });

  it.each(['timeline', 'blueLive'] as const)(
    'does not send a delayed preview to a replacement %s generation',
    async (performanceKind) => {
      let releaseOldPreview: ((ack: RuntimeOperationAck) => void) | null = null;
      let oldPreviewStarted = false;
      const oldClient = makeClient({
        applyOperation: async (operation) => {
          oldClient.applied.push(operation);
          oldPreviewStarted = true;
          return new Promise<RuntimeOperationAck>((resolve) => {
            releaseOldPreview = resolve;
          });
        },
      });
      const bindings = new Map([
        ['Master::level', { kind: 'channel' as const, channel: 'gkMasterLevel' }],
      ]);
      const reconciliation = new ProjectRuntimeReconciliation({ operationTimeoutMs: 0 });
      reconciliation.registerPerformance(performanceKind, 1, oldClient, new Map(bindings));

      const delayedPreview = reconciliation.previewChannelValue({
        ownerKey: 'Master',
        parameterId: 'level',
        value: 0.4,
      });
      await vi.waitFor(() => expect(oldPreviewStarted).toBe(true));

      const replacement = makeClient();
      reconciliation.registerPerformance(performanceKind, 2, replacement, new Map(bindings));
      releaseOldPreview!({ status: 'applied' });

      expect(await delayedPreview).toEqual({
        status: 'rejected',
        message: 'No active performance accepted the preview',
      });
      expect(replacement.applied).toHaveLength(0);

      const freshPreview = await reconciliation.previewChannelValue({
        ownerKey: 'Master',
        parameterId: 'level',
        value: 0.6,
      });
      expect(freshPreview.status).toBe('applied');
      expect(replacement.applied).toHaveLength(1);
      expect((replacement.applied[0] as { value?: number }).value).toBe(0.6);
    },
  );

  it('does not leak a preview across project-replacement disposal and re-registration', async () => {
    let releaseTimelinePreview: ((ack: RuntimeOperationAck) => void) | null = null;
    const oldTimeline = makeClient({
      applyOperation: async (operation) => {
        oldTimeline.applied.push(operation);
        return new Promise<RuntimeOperationAck>((resolve) => {
          releaseTimelinePreview = resolve;
        });
      },
    });
    const oldBlueLive = makeClient();
    const bindings = new Map([
      ['Master::level', { kind: 'channel' as const, channel: 'gkMasterLevel' }],
    ]);
    const reconciliation = new ProjectRuntimeReconciliation({ operationTimeoutMs: 0 });
    reconciliation.registerPerformance('timeline', 1, oldTimeline, new Map(bindings));
    reconciliation.registerPerformance('blueLive', 1, oldBlueLive, new Map(bindings));

    const delayedPreview = reconciliation.previewChannelValue({
      ownerKey: 'Master',
      parameterId: 'level',
      value: 0.2,
    });
    await vi.waitFor(() => expect(releaseTimelinePreview).not.toBeNull());

    // A project replacement disposes every old performance before the new
    // project starts its replacement generations.
    reconciliation.stopPerformance('timeline');
    reconciliation.stopPerformance('blueLive');
    const newTimeline = makeClient();
    const newBlueLive = makeClient();
    reconciliation.registerPerformance('timeline', 2, newTimeline, new Map(bindings));
    reconciliation.registerPerformance('blueLive', 2, newBlueLive, new Map(bindings));
    releaseTimelinePreview!({ status: 'applied' });

    expect(await delayedPreview).toEqual({
      status: 'rejected',
      message: 'No active performance accepted the preview',
    });
    expect(oldBlueLive.applied).toHaveLength(0);
    expect(newTimeline.applied).toHaveLength(0);
    expect(newBlueLive.applied).toHaveLength(0);

    const freshPreview = await reconciliation.previewChannelValue({
      ownerKey: 'Master',
      parameterId: 'level',
      value: 0.8,
    });
    expect(freshPreview.status).toBe('applied');
    expect(newTimeline.applied).toHaveLength(1);
    expect(newBlueLive.applied).toHaveLength(1);
    expect((newTimeline.applied[0] as { value?: number }).value).toBe(0.8);
    expect((newBlueLive.applied[0] as { value?: number }).value).toBe(0.8);
  });

  it('batches contiguous channel-value operations via applyChannelValues when supported', async () => {
    const batchCalls: Array<Array<{ channel: string; value: number }>> = [];
    const singleCalls: Array<{ channel: string; value: number }> = [];
    const client = makeClient({
      applyOperation: async (operation) => {
        if (operation.kind === 'channel-value') {
          singleCalls.push({ channel: operation.channel, value: operation.value });
        }
        return { status: 'applied' };
      },
      applyChannelValues: async (operations) => {
        batchCalls.push(operations.map((op) => ({ channel: op.channel, value: op.value })));
        return { status: 'applied' };
      },
    });

    const reconciliation = new ProjectRuntimeReconciliation();
    reconciliation.registerPerformance(
      'timeline',
      1,
      client,
      new Map([
        ['c1::level', { kind: 'channel', channel: 'gk_c1_level' }],
        ['c1::stereoPanMode', { kind: 'channel', channel: 'gk_c1_pan_mode' }],
        ['c1::panWidth', { kind: 'channel', channel: 'gk_c1_pan_width' }],
        ['c1::dualPanLeft', { kind: 'channel', channel: 'gk_c1_dual_left' }],
        ['c1::dualPanRight', { kind: 'channel', channel: 'gk_c1_dual_right' }],
      ]),
    );

    const outcomes = await reconciliation.reconcileCommit({
      documentId: 'doc-batch',
      revision: 1,
      patches: [
        {
          mixer: {
            type: 'updateChannel',
            channelId: 'c1',
            patch: {
              level: -3,
              stereoPanMode: 'stereoPan',
              panWidth: 0.75,
              dualPanLeft: 0.2,
              dualPanRight: 0.8,
            },
          },
        },
      ],
    });

    expect(outcomes).toHaveLength(1);
    expect(outcomes[0]?.status).toBe('applied');
    expect(singleCalls).toHaveLength(0);
    expect(batchCalls).toEqual([
      [
        { channel: 'gk_c1_level', value: -3 },
        { channel: 'gk_c1_pan_mode', value: 1 },
        { channel: 'gk_c1_pan_width', value: 0.75 },
        { channel: 'gk_c1_dual_left', value: 0.2 },
        { channel: 'gk_c1_dual_right', value: 0.8 },
      ],
    ]);

    batchCalls.length = 0;
    const previewAck = await reconciliation.previewChannelValues({
      entries: [
        { channel: 'gk_c1_pan_width', value: 0.5 },
        { channel: 'gk_c1_dual_left', value: 0.25 },
        { channel: 'gk_c1_pan_width', value: 0.6 },
      ],
    });
    expect(previewAck).toEqual({ status: 'applied' });
    expect(singleCalls).toHaveLength(0);
    expect(batchCalls).toEqual([
      [
        { channel: 'gk_c1_dual_left', value: 0.25 },
        { channel: 'gk_c1_pan_width', value: 0.6 },
      ],
    ]);
  });

  it('chunks channel-value batches exceeding 256 entries and catches preview timeouts cleanly', async () => {
    const batchSizes: number[] = [];
    const singleChannels: string[] = [];
    let hangNextCall = false;
    const reconciliation = new ProjectRuntimeReconciliation({ operationTimeoutMs: 25 });
    const client = makeClient({
      applyOperation: async (operation) => {
        if (operation.kind === 'channel-value') singleChannels.push(operation.channel);
        return { status: 'applied' as const };
      },
      applyChannelValues: async (operations) => {
        if (hangNextCall) {
          return new Promise<RuntimeOperationAck>(() => {});
        }
        batchSizes.push(operations.length);
        return { status: 'applied' as const };
      },
    });
    const bindings = new Map<string, RuntimeBinding>();
    const entries: Array<{ ownerKey: string; parameterId: string; value: number }> = [];
    for (let i = 0; i < 257; i += 1) {
      const channel = `gk_bulk_${i}`;
      bindings.set(`inst:1::p_${i}`, { kind: 'channel', channel });
      entries.push({ ownerKey: 'inst:1', parameterId: `p_${i}`, value: i / 300 });
    }
    reconciliation.registerPerformance('timeline', 1, client, bindings);

    const bulkAck = await reconciliation.previewChannelValues({ entries });
    expect(bulkAck).toEqual({ status: 'applied' });
    expect(batchSizes).toEqual([256]);
    expect(singleChannels).toEqual(['gk_bulk_256']);

    hangNextCall = true;
    const timeoutAck = await reconciliation.previewChannelValues({
      entries: [
        { ownerKey: 'inst:1', parameterId: 'p_0', value: 0.1 },
        { ownerKey: 'inst:1', parameterId: 'p_1', value: 0.2 },
      ],
    });
    expect(timeoutAck).toEqual({
      status: 'rejected',
      message: 'No active performance accepted the preview',
    });
  });

  it('halts multi-chunk channel batch dispatch when playback is stopped or replaced mid-batch', async () => {
    let releaseFirstChunk!: (ack: RuntimeOperationAck) => void;
    let markFirstChunkStarted!: () => void;
    const firstChunkStarted = new Promise<void>((resolve) => {
      markFirstChunkStarted = resolve;
    });
    const singleChannels: string[] = [];
    const replacementSingleChannels: string[] = [];
    const replacementBatchSizes: number[] = [];

    const reconciliation = new ProjectRuntimeReconciliation();
    const initialClient = makeClient({
      applyOperation: async (operation) => {
        if (operation.kind === 'channel-value') singleChannels.push(operation.channel);
        return { status: 'applied' as const };
      },
      applyChannelValues: () => {
        markFirstChunkStarted();
        return new Promise<RuntimeOperationAck>((resolve) => {
          releaseFirstChunk = resolve;
        });
      },
    });
    const replacementClient = makeClient({
      applyOperation: async (operation) => {
        if (operation.kind === 'channel-value') replacementSingleChannels.push(operation.channel);
        return { status: 'applied' as const };
      },
      applyChannelValues: async (operations) => {
        replacementBatchSizes.push(operations.length);
        return { status: 'applied' as const };
      },
    });

    const bindings = new Map<string, RuntimeBinding>();
    const entries: Array<{ ownerKey: string; parameterId: string; value: number }> = [];
    for (let i = 0; i < 257; i += 1) {
      const channel = `gk_bulk_${i}`;
      bindings.set(`inst:1::p_${i}`, { kind: 'channel', channel });
      entries.push({ ownerKey: 'inst:1', parameterId: `p_${i}`, value: i / 300 });
    }
    reconciliation.registerPerformance('timeline', 1, initialClient, bindings);

    const previewPromise = reconciliation.previewChannelValues({ entries });
    await firstChunkStarted;

    reconciliation.stopPerformance('timeline');
    reconciliation.registerPerformance('timeline', 2, replacementClient, bindings);
    releaseFirstChunk({ status: 'applied' });

    const ack = await previewPromise;
    expect(ack).toEqual({
      status: 'rejected',
      message: 'No active performance accepted the preview',
    });
    expect(singleChannels).toEqual([]);
    expect(replacementSingleChannels).toEqual([]);
    expect(replacementBatchSizes).toEqual([]);
  });

  it('preserves single-write fallback when batching is unsupported or fails atomic pre-validation', async () => {
    const ops = [
      {
        kind: 'channel-value' as const,
        ownerKey: 'c1',
        parameterId: 'level',
        channel: 'ch1',
        value: 0.25,
      },
      {
        kind: 'channel-value' as const,
        ownerKey: 'c2',
        parameterId: 'level',
        channel: 'ch2',
        value: 0.75,
      },
    ];

    const unsupportedSingleWrites: Array<[string, number]> = [];
    const unsupportedBatch = vi.fn();
    expect(
      await applyRuntimeChannelValuesBatch(ops, {
        supportsBatchChannels: () => false,
        setChannels: unsupportedBatch,
        setChannel: async (channel, value) => {
          unsupportedSingleWrites.push([channel, value]);
          return { ok: true };
        },
      }),
    ).toEqual({ status: 'applied' });
    expect(unsupportedBatch).not.toHaveBeenCalled();
    expect(unsupportedSingleWrites).toEqual([
      ['ch1', 0.25],
      ['ch2', 0.75],
    ]);

    const automatedFallbackWrites: Array<[string, number]> = [];
    expect(
      await applyRuntimeChannelValuesBatch(ops, {
        supportsBatchChannels: () => true,
        setChannels: async () => ({
          ok: false,
          message: 'Cannot set automated channel during playback: ch1',
        }),
        setChannel: async (channel, value) => {
          automatedFallbackWrites.push([channel, value]);
          return channel === 'ch1'
            ? { ok: false, message: 'Cannot set automated channel during playback: ch1' }
            : { ok: true };
        },
      }),
    ).toEqual({ status: 'rejected', message: 'Cannot set automated channel during playback: ch1' });
    expect(automatedFallbackWrites).toEqual([
      ['ch1', 0.25],
      ['ch2', 0.75],
    ]);

    const missingChannelWrites: Array<[string, number]> = [];
    expect(
      await applyRuntimeChannelValuesBatch(ops, {
        supportsBatchChannels: () => true,
        setChannels: async () => ({
          ok: false,
          message: 'Channel not found: ch1',
        }),
        setChannel: async (channel, value) => {
          missingChannelWrites.push([channel, value]);
          return channel === 'ch1'
            ? { ok: false, message: 'Channel not found: ch1' }
            : { ok: true };
        },
      }),
    ).toEqual({ status: 'rejected', message: 'Channel not found: ch1' });
    expect(missingChannelWrites).toEqual([
      ['ch1', 0.25],
      ['ch2', 0.75],
    ]);

    const transportFallback = vi.fn();
    expect(
      await applyRuntimeChannelValuesBatch(ops, {
        supportsBatchChannels: () => true,
        setChannels: async () => ({
          ok: false,
          message: 'Channel batch queue is full; retry at the next control boundary',
        }),
        setChannel: transportFallback,
      }),
    ).toEqual({
      status: 'rejected',
      message: 'Channel batch queue is full; retry at the next control boundary',
    });
    expect(transportFallback).not.toHaveBeenCalled();

    const incompleteHandshakeFallback = vi.fn();
    expect(
      await applyRuntimeChannelValuesBatch(ops, {
        supportsBatchChannels: () => true,
        setChannels: async () => ({
          ok: false,
          message: 'Batch channels require a completed capability handshake',
        }),
        setChannel: incompleteHandshakeFallback,
      }),
    ).toEqual({
      status: 'rejected',
      message: 'Batch channels require a completed capability handshake',
    });
    expect(incompleteHandshakeFallback).not.toHaveBeenCalled();

    let current = true;
    const partialWrites: Array<[string, number]> = [];
    expect(
      await applyRuntimeChannelValuesBatch(ops, {
        isCurrent: () => current,
        supportsBatchChannels: () => false,
        setChannels: vi.fn(),
        setChannel: async (channel, value) => {
          partialWrites.push([channel, value]);
          current = false;
          return { ok: true };
        },
      }),
    ).toEqual({
      status: 'rejected',
      message: 'Performance is no longer active',
    });
    expect(partialWrites).toEqual([['ch1', 0.25]]);
  });

  it('skips individual fallback when a batch times out before rejecting with Channel not found', async () => {
    let releaseBatch!: (result: { ok: boolean; message?: string }) => void;
    const singleChannels: string[] = [];
    const reconciliation = new ProjectRuntimeReconciliation({ operationTimeoutMs: 25 });
    const client = makeClient({
      applyChannelValues: (operations, isExecutionCurrent) =>
        applyRuntimeChannelValuesBatch(operations, {
          isCurrent: isExecutionCurrent,
          supportsBatchChannels: () => true,
          setChannels: () =>
            new Promise<{ ok: boolean; message?: string }>((resolve) => {
              releaseBatch = resolve;
            }),
          setChannel: async (channel) => {
            singleChannels.push(channel);
            return { ok: true };
          },
        }),
    });
    reconciliation.registerPerformance('timeline', 1, client, new Map());

    const timeoutAck = await reconciliation.previewChannelValues({
      entries: [
        { channel: 'ch1', value: 0.1 },
        { channel: 'ch2', value: 0.2 },
      ],
    });
    expect(timeoutAck).toEqual({
      status: 'rejected',
      message: 'No active performance accepted the preview',
    });

    releaseBatch({ ok: false, message: 'Channel not found: ch1' });
    await Promise.resolve();
    await Promise.resolve();
    expect(singleChannels).toEqual([]);
  });

  it('halts individual fallback immediately when the preview gesture is closed mid-fallback', async () => {
    let releaseFirstSingle!: () => void;
    const singleChannels: string[] = [];
    const reconciliation = new ProjectRuntimeReconciliation();
    const client = makeClient({
      applyChannelValues: (operations, isExecutionCurrent) =>
        applyRuntimeChannelValuesBatch(operations, {
          isCurrent: isExecutionCurrent,
          supportsBatchChannels: () => true,
          setChannels: async () => ({
            ok: false,
            message: 'Channel not found: ch1',
          }),
          setChannel: async (channel) => {
            singleChannels.push(channel);
            await new Promise<void>((resolve) => {
              releaseFirstSingle = resolve;
            });
            return { ok: true };
          },
        }),
    });
    reconciliation.registerPerformance('timeline', 1, client, new Map());

    const previewPromise = reconciliation.previewChannelValues({
      entries: [
        { channel: 'ch1', value: 0.1 },
        { channel: 'ch2', value: 0.2 },
      ],
      gestureId: 'gesture-fallback-close',
    });

    await vi.waitFor(() => expect(singleChannels).toEqual(['ch1']));
    const drainPromise = reconciliation.drainPreviews('gesture-fallback-close');
    expect(reconciliation.isGestureClosed('gesture-fallback-close')).toBe(true);

    releaseFirstSingle();
    const ack = await previewPromise;
    await drainPromise;
    expect(ack).toEqual({
      status: 'rejected',
      message: 'No active performance accepted the preview',
    });
    expect(singleChannels).toEqual(['ch1']);
  });
});

describe('Runtime Score revision publication', () => {
  it('keeps one submitted snapshot and recovers all edits after a preparation failure', async () => {
    const publisher = new RuntimeScorePublisher();
    const snapshots: Array<{ revision: bigint; events: readonly string[] }> = [];
    const outcomes: string[] = [];
    let resolveAdoption: (() => void) | undefined;
    let sourceA = 'initial A';
    let sourceB = 'initial B';
    publisher.start({
      documentId: 'current',
      revision: 1n,
      prepare: (revision) =>
        sourceA === 'invalid A'
          ? { ok: false, reason: 'Invalid source A' }
          : { ok: true, snapshot: { revision, events: [sourceA, sourceB] } },
      submit: async (snapshot) => {
        snapshots.push(snapshot);
        await new Promise<void>((resolve) => {
          resolveAdoption = resolve;
        });
        return { ok: true, appliedRevision: snapshot.revision };
      },
      report: (_revision, diagnostic) => outcomes.push(diagnostic?.kind ?? 'applied'),
    });
    sourceA = 'invalid A';
    publisher.onCommit('current', 1);
    await vi.waitFor(() => expect(outcomes).toEqual(['pending', 'failed']));
    sourceA = 'repaired A';
    publisher.onCommit('current', 2);
    await vi.waitFor(() => expect(snapshots).toHaveLength(1));
    sourceB = 'edited B';
    publisher.onCommit('current', 3);
    expect(snapshots).toHaveLength(1);
    resolveAdoption?.();
    await vi.waitFor(() => expect(snapshots).toHaveLength(2));
    expect(snapshots[1]).toEqual({ revision: 4n, events: ['repaired A', 'edited B'] });
    resolveAdoption?.();
    await vi.waitFor(() => expect(outcomes.at(-1)).toBe('applied'));
  });

  it('suppresses late adoption after Stop or a new document owns playback', async () => {
    const publisher = new RuntimeScorePublisher();
    const outcome = vi.fn();
    let resolveAdoption: (() => void) | undefined;
    const submit = vi.fn(async (_snapshot: bigint, isCurrent: () => boolean) => {
      await new Promise<void>((resolve) => {
        resolveAdoption = resolve;
      });
      expect(isCurrent()).toBe(false);
      return { ok: true, appliedRevision: 2n } as const;
    });
    publisher.start({
      documentId: 'old',
      revision: 1n,
      prepare: (revision) => ({ ok: true, snapshot: revision }),
      submit,
      report: outcome,
    });
    publisher.onCommit('old', 1);
    await vi.waitFor(() => expect(submit).toHaveBeenCalledOnce());
    publisher.stop();
    publisher.start({
      documentId: 'new',
      revision: 1n,
      prepare: (revision) => ({ ok: true, snapshot: revision }),
      submit,
      report: outcome,
    });
    publisher.onCommit('old', 2);
    resolveAdoption?.();
    await Promise.resolve();
    await Promise.resolve();
    expect(outcome).toHaveBeenCalledExactlyOnceWith(2n, {
      kind: 'pending',
      reason: 'Preparing the latest Score revision',
    });
  });

  it('routes reconcileCommit through RuntimeScorePublisher with independent duplicated/replaced identities (T025)', async () => {
    const data = new BlueData();
    data.getMixer().setEnabled(false);
    const instrument = new GenericInstrument();
    instrument.setText('aout oscili p5, p4\nouts aout, aout');
    data.getArrangement().addInstrument(instrument, '1');
    const roll = new PianoRoll();
    roll.setTimeBehavior(TimeBehavior.NONE);
    roll.setSubjectiveDuration(TimeDuration.beats(8));
    const noteA = new PianoNote();
    noteA.start = 0;
    noteA.duration = 1;
    noteA.initFields(roll.getFieldDefinitions());
    const noteB = new PianoNote();
    noteB.start = 2;
    noteB.duration = 1;
    noteB.initFields(roll.getFieldDefinitions());
    roll.addNote(noteA);
    roll.addNote(noteB);
    (data.getScore()[0] as PolyObject)[0]!.push(roll);

    const publisher = new RuntimeScorePublisher();
    const reconciliation = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit: (req) => publisher.onCommit(req.documentId, req.revision),
    });

    const submittedKeys: Array<{ revision: bigint; keys: string[] }> = [];
    const diagnostics: string[] = [];
    publisher.start({
      documentId: 'doc-t025',
      revision: 1n,
      prepare: (revision) => {
        const prepared = prepareRuntimeScore(data, {
          getSourceIdentity: getRuntimeScoreSourceIdentity,
        });
        return prepared.eligible
          ? { ok: true, snapshot: { revision, keys: prepared.events.map((e) => e.key) } }
          : { ok: false, reason: prepared.reason };
      },
      submit: async (snapshot) => {
        submittedKeys.push(snapshot);
        return { ok: true, appliedRevision: snapshot.revision };
      },
      report: (_revision, diagnostic) => {
        diagnostics.push(diagnostic?.kind ?? 'applied');
      },
    });

    const baseline = prepareRuntimeScore(data, {
      getSourceIdentity: getRuntimeScoreSourceIdentity,
    });
    if (!baseline.eligible) throw new Error(baseline.reason);
    const [origKeyA, origKeyB] = baseline.events.map((e) => e.key);

    // Move noteA, duplicate roll, and replace noteB -> duplicated & replaced get independent keys, noteA keeps hers
    noteA.start = 0.25;
    const duplicatedRoll = roll.deepCopy() as PianoRoll;
    (data.getScore()[0] as PolyObject)[0]!.push(duplicatedRoll);
    roll.setNotes([noteA, new PianoNote(noteB)]);

    await reconciliation.reconcileCommit({
      documentId: 'doc-t025',
      revision: 1,
      patches: [{ transport: { renderStartTime: 0 } }],
    });
    await vi.waitFor(() => expect(submittedKeys).toHaveLength(1));

    const nextKeys = submittedKeys[0]!.keys;
    expect(nextKeys).toHaveLength(4);
    expect(new Set(nextKeys).size).toBe(4);
    expect(nextKeys).toContain(origKeyA);
    expect(nextKeys).not.toContain(origKeyB);
    expect(diagnostics).toEqual(['pending', 'applied']);
    publisher.stop();
  });
});

describe('Blue Live input ownership alongside Runtime Score (T034)', () => {
  const livingOceanPath = path.resolve(
    __dirname,
    '../../../../examples/pieces/stevenYi/06_theLivingOcean/the_living_ocean.blue',
  );

  function createRuntimeScoreTestData(): BlueData {
    const data = new BlueData();
    data.getMixer().setEnabled(false);
    const instrument = new GenericInstrument();
    instrument.setText('aout oscili p5, p4\nouts aout, aout');
    data.getArrangement().addInstrument(instrument, '1');
    const roll = new PianoRoll();
    roll.setTimeBehavior(TimeBehavior.NONE);
    roll.setSubjectiveDuration(TimeDuration.beats(8));
    const note = new PianoNote();
    note.start = 0;
    note.duration = 2;
    note.initFields(roll.getFieldDefinitions());
    roll.addNote(note);
    (data.getScore()[0] as PolyObject)[0]!.push(roll);
    return data;
  }

  it('preserves the_living_ocean.blue Sets and scopes Live and Runtime Score operations to their owners', async () => {
    const rawXml = readFileSync(livingOceanPath, 'utf8');
    const loaded = readProjectXml(rawXml, {
      kind: 'project',
      label: 'the_living_ocean.blue',
      nativePath: livingOceanPath,
    });
    expect(loaded.ok).toBe(true);
    if (!loaded.ok) throw new Error('Failed to load the_living_ocean.blue');
    const livingOcean = loaded.value;
    const beforeXml = livingOcean.saveToString();

    // Fixture loads cleanly with its existing Live Sets and rejects Runtime Score without mutating XML or Live Sets
    const liveSets = livingOcean.getLiveData().getLiveObjectSets().getSets();
    expect(liveSets.map((set) => set.getName())).toEqual([
      'Set 1',
      'Set 2',
      'Set 3',
      'Set 4',
      'Set 5',
      'Set 6',
      'Set 8',
    ]);
    expect(prepareRuntimeScore(livingOcean)).toMatchObject({ eligible: false });
    expect(livingOcean.saveToString()).toBe(beforeXml);

    // Enable the first LiveObject in Set 1 on an isolated copy so Repeat triggers it cleanly
    const liveProject = livingOcean.deepCopy() as BlueData;
    const set1Ids = liveSets[0]!.getLiveObjectIds();
    expect(set1Ids.length).toBeGreaterThan(0);
    const targetLiveObj = liveProject
      .getLiveData()
      .getLiveObjectBins()
      .getLiveObjectByUniqueId(set1Ids[0]!);
    expect(targetLiveObj).not.toBeNull();
    targetLiveObj!.setEnabled(true);
    liveProject.getLiveData().setTempo(120);
    liveProject.getLiveData().setRepeat(1);
    liveProject.getLiveData().setRepeatEnabled(true);

    const liveSessionId = 11;
    const submitInput = vi.fn(async (batch: ProjectInputBatch) => ({
      ok: true as const,
      receipt: { identity: batch.identity, disposition: 'admitted' as const, diagnostic: '' },
    }));
    const retainedUses: Array<ReturnType<typeof vi.fn>> = [];
    const blueLiveSession = new ProjectPerformance({
      generation: liveSessionId,
      snapshot: () => ({ sampleRate: 48000, appliedRevision: 1n }),
      targets: () =>
        liveProject
          .getArrangement()
          .getArrangement()
          .filter(({ enabled }) => enabled)
          .map(({ arrangementId }) => ({
            kind: 'orchestra',
            assignmentId: arrangementId,
            runtimeInstrumentId: /^\d+$/.test(arrangementId)
              ? Number(arrangementId)
              : arrangementId,
          })),
      retain: () => {
        const release = vi.fn();
        retainedUses.push(release);
        return release;
      },
      fault: (diagnostic) => {
        throw new Error(diagnostic);
      },
      diagnostic: vi.fn(),
      transport: {
        owner: { sessionId: 101n, generation: BigInt(liveSessionId) },
        isCurrent: () => true,
        client: {
          projectInputBatch: submitInput,
          projectInputRelease: vi.fn(),
          projectInputPanic: vi.fn(),
          readProjectInputReceipts: vi.fn(),
        },
      },
    });
    expect(blueLiveSession.isRunning()).toBe(true);

    // Isolated Runtime Score engine session + publisher
    const runtimeClient = new FakeEngineClient({
      endpoint: 'tcp://localhost:5555',
      pubEndpoint: 'tcp://localhost:5556',
    });
    const runtimeChild = new FakeChildProcess(9202);
    const runtimePublishedRevisions: bigint[] = [];
    const runtimeControls: Array<{ kind: string; positionBeat?: number }> = [];
    Object.assign(runtimeClient, {
      supportsRuntimeScore: () => true,
      getRuntimeScoreStatus: vi.fn(async (owner?: RuntimeScoreOwner) => ({
        ok: true as const,
        status: {
          readiness: 'ready' as const,
          owner: owner ?? { sessionId: 0n, generation: 33n },
          transport: 'playing' as const,
          frame: 20n,
          positionBeat: 1,
          positionSeconds: 1,
          acceptedRevision: runtimePublishedRevisions.at(-1) ?? 0n,
          appliedRevision: runtimePublishedRevisions.at(-1) ?? 0n,
          lastDispatchError: 0,
        },
      })),
      publishRuntimeScore: vi.fn(async (candidate: RuntimeScoreCandidate) => {
        runtimePublishedRevisions.push(candidate.revision);
        return {
          ok: true as const,
          result: { identity: candidate.revision, code: 'applied' as const, effectiveFrame: 20n },
        };
      }),
      controlRuntimeScore: vi.fn(async (control: RuntimeScoreControl) => {
        runtimeControls.push({
          kind: control.kind,
          ...('positionBeat' in control ? { positionBeat: control.positionBeat } : {}),
        });
        return {
          ok: true as const,
          result: { identity: control.commandId, code: 'applied' as const, effectiveFrame: 20n },
        };
      }),
    });
    const runtimeBridge = new EngineBridge(
      { webContents: { send: vi.fn() } } as never,
      'blue-engine',
      5555,
      5556,
      'realtime',
    );
    const runtimeSession = new EngineSession(
      { kind: 'realtime', enginePath: 'blue-engine' },
      {
        spawn: () => runtimeChild as never,
        createClient: () => runtimeClient as never,
        registerManifest: async () => '/tmp/runtime-score-t034.json',
        removeManifest: async () => {},
      },
    );
    await runtimeSession.spawn();
    await runtimeSession.awaitReady();
    (
      runtimeBridge as unknown as {
        startEngine: () => Promise<{ ok: boolean }>;
        activeSession: EngineSession;
      }
    ).startEngine = vi.fn(async () => ({ ok: true }));
    (runtimeBridge as unknown as { activeSession: EngineSession }).activeSession = runtimeSession;

    // Shared ProjectRuntimeReconciliation with independent 'timeline' and 'blueLive' slots
    const timelineOps: RuntimeWorkOperation[] = [];
    const blueLiveOps: RuntimeWorkOperation[] = [];
    const publisher = new RuntimeScorePublisher();
    const reconciliation = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit: (req) => publisher.onCommit(req.documentId, req.revision),
    });
    reconciliation.registerPerformance('timeline', 1, {
      applyOperation: async (op) => {
        timelineOps.push(op);
        return { status: 'applied' };
      },
    });
    reconciliation.registerPerformance('blueLive', 1, {
      applyOperation: async (op) => {
        blueLiveOps.push(op);
        return { status: 'applied' };
      },
    });

    const controller = new BlueLiveTriggerController({
      getCanonicalProject: () => liveProject,
      getProjectSessionId: () => 1,
      getDocumentRevision: () => 1,
      getBlueLiveSession: () => blueLiveSession,
      getJavaScriptSession: () => null,
      getJavaRuntimeSessionManager: () => null,
      getCurrentFilePath: () => null,
    });

    // 1. Trigger a LiveObject from Set 1 + Repeat schedule + blue-live-repeat reconciliation
    const singleTrigger = await controller.trigger({ mode: 'selected', liveObjectId: set1Ids[0]! });
    expect(singleTrigger).toMatchObject({
      ok: true,
      status: 'submitted',
      blueLiveSessionId: liveSessionId,
    });
    expect(controller.syncRepeatSchedule()).toEqual({ ok: true });
    await reconciliation.reconcileCommit({
      documentId: 'doc-live',
      revision: 1,
      patches: [
        {
          blueLive: {
            type: 'updateTempoRepeat',
            patch: { tempo: 120, repeat: 1, repeatEnabled: true },
          },
        },
      ],
    });
    expect(blueLiveOps).toEqual([{ kind: 'blue-live-repeat', ownerKey: 'blueLive' }]);
    expect(timelineOps).toEqual([]);

    // 2. Start Runtime Score concurrently, publish an edit, and seek
    const runtimeData = createRuntimeScoreTestData();
    const initialPrepared = prepareRuntimeScore(runtimeData, {
      getSourceIdentity: getRuntimeScoreSourceIdentity,
    });
    if (!initialPrepared.eligible) throw new Error(initialPrepared.reason);
    const startRuntime = await runtimeBridge.playCSD(
      initialPrepared.startup.csdText,
      undefined,
      undefined,
      undefined,
      [],
      undefined,
      undefined,
      {
        candidate: {
          revision: 1n,
          endBeat: initialPrepared.endBeat,
          tailSeconds: initialPrepared.tailSeconds,
          tempo: initialPrepared.tempo,
          events: initialPrepared.events.map(({ startBeat, endBeat, pfields }, i) => ({
            startBeat,
            endBeat,
            pfields,
            key: BigInt(i + 1),
          })),
          automations: [],
        },
        startBeat: 0,
        loop: null,
        documentId: 'doc-score',
        isCurrent: () => true,
      },
    );
    expect(startRuntime).toEqual({ ok: true });
    expect(runtimeBridge.hasRuntimeScorePlayback()).toBe(true);

    publisher.start({
      documentId: 'doc-score',
      revision: 1n,
      prepare: (revision) => {
        const prepared = prepareRuntimeScore(runtimeData, {
          getSourceIdentity: getRuntimeScoreSourceIdentity,
        });
        return prepared.eligible
          ? {
              ok: true,
              snapshot: {
                revision,
                endBeat: prepared.endBeat,
                tailSeconds: prepared.tailSeconds,
                tempo: prepared.tempo,
                events: prepared.events.map(({ startBeat, endBeat, pfields }, i) => ({
                  startBeat,
                  endBeat,
                  pfields,
                  key: BigInt(i + 1),
                })),
                automations: [],
              },
            }
          : { ok: false, reason: prepared.reason };
      },
      submit: (snapshot, isCurrent) =>
        runtimeBridge.publishRuntimeScoreRevision(snapshot, isCurrent),
      report: () => {},
    });

    // Publish Runtime Score edit while Blue Live continues running and triggering
    await reconciliation.reconcileCommit({
      documentId: 'doc-score',
      revision: 1,
      patches: [{ transport: { renderStartTime: 1 } }],
    });
    await vi.waitFor(() => expect(runtimePublishedRevisions).toEqual([1n, 2n]));

    const runtimeSessionId = runtimeBridge.getRuntimeScoreSessionId()!;
    await expect(
      runtimeBridge.runtimeScoreControl({
        sessionId: runtimeSessionId,
        type: 'seek',
        positionBeat: 3,
      }),
    ).resolves.toEqual({ status: 'applied' });
    expect(runtimeControls).toContainEqual({ kind: 'seek', positionBeat: 3 });

    // Blue Live session and trigger dispatch remain completely unaffected by Runtime Score start/publish/seek
    expect(blueLiveSession.isRunning()).toBe(true);
    expect(blueLiveSession.getStatus().sessionId).toBe(liveSessionId);
    const enabledTrigger = await controller.trigger({ mode: 'enabled' });
    expect(enabledTrigger).toMatchObject({
      ok: true,
      status: 'submitted',
      blueLiveSessionId: liveSessionId,
    });
    expect(submitInput.mock.calls.length).toBeGreaterThanOrEqual(2);
    expect(submitInput.mock.calls.every(([batch]) => batch.rows.length > 0)).toBe(true);
    expect(submitInput.mock.calls.every(([batch]) => batch.identity.session === 101n)).toBe(true);
    expect(runtimeClient.scoresRead).toEqual(['f 0 z\n\ne']);

    // 3. Stop and replace Runtime Score session -> Blue Live stays running & unaffected
    publisher.stop();
    reconciliation.stopPerformance('timeline');
    await runtimeBridge.stopPlayback();
    expect(runtimeBridge.hasRuntimeScorePlayback()).toBe(false);
    expect(blueLiveSession.isRunning()).toBe(true);
    expect(blueLiveSession.getStatus().sessionId).toBe(liveSessionId);

    const triggerAfterRuntimeStop = await controller.trigger({ mode: 'enabled' });
    expect(triggerAfterRuntimeStop).toMatchObject({
      ok: true,
      status: 'submitted',
      blueLiveSessionId: liveSessionId,
    });

    // 4. Stop Blue Live cleanly
    controller.closeGate();
    blueLiveSession.dispose();
    reconciliation.stopPerformance('blueLive');
    expect(blueLiveSession.getStatus().status).toBe('stopped');
    expect(blueLiveSession.isRunning()).toBe(false);
    expect(retainedUses.length).toBeGreaterThanOrEqual(submitInput.mock.calls.length);
    for (const release of retainedUses) expect(release).toHaveBeenCalledOnce();
  });
});

describe('Runtime Score release profile gate (T043)', () => {
  it.each([
    {
      label: 'release-default darwin-arm64 packaged',
      input: { platform: 'darwin' as const, arch: 'arm64', isPackaged: true },
      expected: true,
    },
    {
      label: 'release-default darwin-arm64 unpackaged',
      input: { platform: 'darwin' as const, arch: 'arm64', isPackaged: false },
      expected: true,
    },
    {
      label: 'BLUE_RUNTIME_SCORE_TEST_PROFILE=0 forces fallback on darwin-arm64 unpackaged',
      input: {
        platform: 'darwin' as const,
        arch: 'arm64',
        isPackaged: false,
        testProfileEnv: '0',
      },
      expected: false,
    },
    {
      label: 'BLUE_RUNTIME_SCORE_TEST_PROFILE=0 forces fallback on darwin-arm64 packaged',
      input: {
        platform: 'darwin' as const,
        arch: 'arm64',
        isPackaged: true,
        testProfileEnv: '0',
      },
      expected: false,
    },
    {
      label: 'release-default darwin-x64 stays on whole-CSD',
      input: { platform: 'darwin' as const, arch: 'x64', isPackaged: true },
      expected: false,
    },
    {
      label: 'release-default win32-x64 stays on whole-CSD',
      input: { platform: 'win32' as const, arch: 'x64', isPackaged: true },
      expected: false,
    },
    {
      label: 'release-default linux-x64 stays on whole-CSD',
      input: { platform: 'linux' as const, arch: 'x64', isPackaged: false },
      expected: false,
    },
    {
      label: 'release-default linux-arm64 stays on whole-CSD',
      input: { platform: 'linux' as const, arch: 'arm64', isPackaged: true },
      expected: false,
    },
    {
      label: 'unpackaged BLUE_RUNTIME_SCORE_TEST_PROFILE=1 enables test runs on non-arm64-mac',
      input: {
        platform: 'linux' as const,
        arch: 'x64',
        isPackaged: false,
        testProfileEnv: '1',
      },
      expected: true,
    },
    {
      label: 'packaged app ignores BLUE_RUNTIME_SCORE_TEST_PROFILE=1 on unproven profiles',
      input: {
        platform: 'win32' as const,
        arch: 'x64',
        isPackaged: true,
        testProfileEnv: '1',
      },
      expected: false,
    },
    {
      label: 'unpackaged non-1 test profile env does not enable unproven profiles',
      input: {
        platform: 'darwin' as const,
        arch: 'x64',
        isPackaged: false,
        testProfileEnv: '0',
      },
      expected: false,
    },
  ])('$label', ({ input, expected }) => {
    expect(isRuntimeScoreProfileEnabled(input)).toBe(expected);
  });
});

describe('Runtime Score performance profile before candidate preparation', () => {
  const reference = {
    platform: 'darwin' as const,
    arch: 'arm64',
    isPackaged: true,
    sampleRate: 48000,
    ksmps: 64,
    options: ['-+rtaudio=null', '-odac'],
  };
  it('admits the measured format and gives a whole-CSD reason for other profiles', () => {
    expect(runtimeScoreProfileReason(reference)).toBeUndefined();
    expect(runtimeScoreProfileReason({ ...reference, platform: 'linux' })).toMatch(/platform/i);
    expect(runtimeScoreProfileReason({ ...reference, sampleRate: 44100, ksmps: 32 })).toMatch(
      /48 kHz/,
    );
    expect(
      runtimeScoreProfileReason({ ...reference, options: ['-+rtaudio=coreaudio', '-odac'] }),
    ).toMatch(/null/);
    expect(
      runtimeScoreProfileReason({
        ...reference,
        options: ['-+rtaudio=null', '-odac', '-oout.wav'],
      }),
    ).toMatch(/null/);
  });
});

describe('Phase 7 Convergence: Runtime Score ownership, signature, control decoupling, and labels', () => {
  function createConvergenceProject(): BlueData {
    const data = new BlueData();
    const instrument = new GenericInstrument();
    instrument.setText('aout oscili p5, p4\nblueMixerOut aout, aout');
    data.getArrangement().addInstrument(instrument, '1');
    const mixer = data.getMixer();
    mixer.setEnabled(true);
    const channel = new Channel();
    channel.setAssociation('1');
    channel.setName('1');
    mixer.getChannels().push(channel);
    const roll = new PianoRoll();
    roll.setTimeBehavior(TimeBehavior.NONE);
    roll.setSubjectiveDuration(TimeDuration.beats(8));
    const note = new PianoNote();
    note.start = 0;
    note.duration = 2;
    note.initFields(roll.getFieldDefinitions());
    roll.addNote(note);
    (data.getScore()[0] as PolyObject)[0]!.push(roll);
    return data;
  }

  function moveFirstNote(data: BlueData, deltaStart: number): ProjectDocumentPatch {
    const roll = (data.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
    return {
      score: {
        type: 'updateTypeSpecificEditor',
        target: {
          selectionId: assignScoreObjectId(roll),
          selectedObjectType: 'PianoRoll',
          editorObjectType: 'PianoRoll',
          ownerKind: 'timeline',
          displayContext: 'timeline',
          location: { rootGroupIndex: 0, containerPath: [], layerIndex: 0, objectIndex: 0 },
          supportsTimeBehavior: true,
          supportsRepeatPoint: true,
          supportsNoteProcessorChain: true,
        },
        patch: { pianoRollNoteBatch: { operations: [{ kind: 'move', noteIndex: 0, deltaStart }] } },
      },
    };
  }

  it('keeps a rejected note and Track A mute together while Track B mute, undo and redo stay live (T076)', async () => {
    const data = createConvergenceProject();
    data.getArrangement().addInstrument(new GenericInstrument(), '2');
    const second = new Channel();
    second.setName('2');
    second.setAssociation('2');
    data.getMixer().getChannels().push(second);
    const [trackA, trackB] = data
      .getMixer()
      .getChannels()
      .map((channel) => getMixerChannelSnapshotId(channel));
    const session = new ProjectSession();
    session.replace(data, '/tmp/mixed-tracks.blue');
    const documentId = session.read().documentId!;
    const current = () => session.read().data!;
    const graph = () => buildMixerRouteGraph(current().getMixer());
    const owner = new RuntimeScoreMixerGates(graph());
    const intent = () => resolveMixerGateIntent(current().getMixer())!;
    let audible: { beat: number; gates: number[] } = { beat: 0, gates: [...intent().values] };
    let reject = true;
    const adoptions: (typeof audible)[] = [];
    const report = vi.fn();
    const publisher = new RuntimeScorePublisher();
    publisher.start({
      documentId,
      revision: 1n,
      report,
      prepare(revision) {
        const roll = (current().getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        return { ok: true, snapshot: { revision, beat: roll.getNotes()[0]!.getStart() } };
      },
      async submit(snapshot, _current, _label, withGates) {
        const change = withGates ? owner.pending() : undefined;
        const gates = change?.values() ?? audible.gates;
        if (reject) return { ok: false, message: 'Rejected note revision' };
        audible = { beat: snapshot.beat, gates: [...gates] };
        change?.applied();
        adoptions.push(audible);
        return { ok: true, appliedRevision: snapshot.revision };
      },
    });
    const reconciliation = new ProjectRuntimeReconciliation({
      resolveMixerGates: intent,
      resolveRuntimeScoreGateChange: (kind) => owner.observe(graph(), kind),
      onRuntimeScoreCommit: (edit, kind) =>
        publisher.onCommit(documentId, edit.revision, edit.label, kind),
    });
    reconciliation.registerPerformance(
      'timeline',
      1,
      {
        async applyOperation(op) {
          if (op.kind !== 'mixer-gates') throw new Error(op.kind);
          audible.gates = [...(op.change?.values() ?? op.values)];
          op.change?.applied();
          return { status: 'applied' };
        },
      },
      new Map([['mixer-gates::gates', { kind: 'mixer-gates', signature: intent().signature }]]),
      { runtimeScoreOwned: true },
    );
    const history = new ProjectHistory({ session, reconciliation });
    const ctx = new MockHistoryContext('tracks');
    const mute = (channelId: string): ProjectDocumentPatch => ({
      mixer: { type: 'updateChannel', channelId, patch: { muted: true } },
    });
    const commit = (rev: number, label: string, patches: ProjectDocumentPatch[]) =>
      history.commit(ctx.nextCommitRequest(documentId, rev, label, patches));
    expect(
      (await commit(0, 'Move and mute A', [moveFirstNote(current(), 1), mute(trackA!)])).status,
    ).toBe('committed');
    await vi.waitFor(() => expect(report.mock.lastCall?.[1]?.kind).toBe('failed'));
    expect(audible).toEqual({ beat: 0, gates: [1, 1, 1] });
    expect((await commit(1, 'Mute B', [mute(trackB!)])).status).toBe('committed');
    expect(audible).toEqual({ beat: 0, gates: [1, 0, 1] });
    expect((await history.undo(ctx.nextUndoRequest(documentId, 2))).status).toBe('committed');
    expect(audible).toEqual({ beat: 0, gates: [1, 1, 1] });
    expect((await history.redo(ctx.nextRedoRequest(documentId, 3))).status).toBe('committed');
    expect(audible).toEqual({ beat: 0, gates: [1, 0, 1] });
    expect(report.mock.lastCall?.[1]?.kind).toBe('failed');
    reject = false;
    expect((await commit(4, 'Repair note', [moveFirstNote(current(), 1)])).status).toBe(
      'committed',
    );
    await vi.waitFor(() => expect(report).toHaveBeenLastCalledWith(6n));
    expect(adoptions).toEqual([{ beat: 2, gates: [0, 0, 1] }]);

    expect((await history.undo(ctx.nextUndoRequest(documentId, 5))).status).toBe('committed');
    await vi.waitFor(() => expect(report).toHaveBeenLastCalledWith(7n));
    expect(audible).toEqual({ beat: 1, gates: [0, 0, 1] });
    expect((await history.undo(ctx.nextUndoRequest(documentId, 6))).status).toBe('committed');
    expect(audible).toEqual({ beat: 1, gates: [0, 1, 1] });
    expect((await history.undo(ctx.nextUndoRequest(documentId, 7))).status).toBe('committed');
    await vi.waitFor(() => expect(report).toHaveBeenLastCalledWith(9n));
    expect(audible).toEqual({ beat: 0, gates: [1, 1, 1] });
    expect((await history.redo(ctx.nextRedoRequest(documentId, 8))).status).toBe('committed');
    await vi.waitFor(() => expect(report).toHaveBeenLastCalledWith(10n));
    expect(audible).toEqual({ beat: 1, gates: [0, 1, 1] });
  });

  it.each(['muted', 'solo'] as const)(
    'recovers rejected independent %s flags on the next confirmed mixer bank (T083)',
    async (flag) => {
      const data = createConvergenceProject();
      data.getArrangement().addInstrument(new GenericInstrument(), '2');
      const b = new Channel();
      b.setName('2');
      b.setAssociation('2');
      data.getMixer().getChannels().push(b);
      const [aId, bId] = data
        .getMixer()
        .getChannels()
        .map((ch) => getMixerChannelSnapshotId(ch));
      const session = new ProjectSession();
      session.replace(data, null);
      const documentId = session.read().documentId!;
      const current = () => session.read().data!;
      const intent = () => resolveMixerGateIntent(current().getMixer())!;
      const owner = new RuntimeScoreMixerGates(buildMixerRouteGraph(data.getMixer()));
      const engine = new FakeMixerGateEngine();
      const banks = new MixerGatePublisher(engine);
      const catalog = createTestGateCatalog(3, intent().signature);
      banks.setBindings('timeline', catalog, { generation: 1 });
      const audible = () =>
        catalog.gates.map(
          (gate) => engine.getBankValue(gate.bankSymbols[engine.appliedToken % 2]!) ?? gate.initial,
        );
      const reconciliation = new ProjectRuntimeReconciliation({
        resolveMixerGates: intent,
        resolveRuntimeScoreGateChange: (kind) =>
          owner.observe(buildMixerRouteGraph(current().getMixer()), kind),
      });
      reconciliation.registerPerformance(
        'timeline',
        1,
        {
          async applyOperation(op) {
            if (op.kind !== 'mixer-gates') throw new Error(op.kind);
            const ack = await banks.publish(
              'timeline',
              op.signature,
              op.change!.values,
              op.expectedGeneration,
              { onApplied: op.change!.applied },
            );
            return ack.ok ? { status: 'applied' } : { status: 'rejected', message: ack.message };
          },
        },
        new Map([['mixer-gates::gates', { kind: 'mixer-gates', signature: catalog.signature }]]),
        { runtimeScoreOwned: true },
      );
      const history = new ProjectHistory({ session, reconciliation });
      const ctx = new MockHistoryContext('mixer');
      const edit = (id: string, value: boolean): ProjectDocumentPatch => ({
        mixer: { type: 'updateChannel', channelId: id, patch: { [flag]: value } },
      });
      const commit = (rev: number, label: string, patches: ProjectDocumentPatch[]) =>
        history.commit(ctx.nextCommitRequest(documentId, rev, label, patches));
      async function applied(action: ReturnType<typeof commit>, expected?: number[]) {
        const result = await action;
        expect(result).toMatchObject({
          status: 'committed',
          runtimeOutcomes: [expect.objectContaining({ status: 'applied' })],
        });
        expect(audible()).toEqual(expected ?? intent().values);
      }
      engine.failureMode = 'stage-failure';
      expect(await commit(0, 'Change Track A', [edit(aId!, true)])).toMatchObject({
        status: 'committed',
        runtimeOutcomes: [expect.objectContaining({ status: 'failed' })],
      });
      expect(audible()).toEqual([1, 1, 1]);
      engine.failureMode = 'none';
      await applied(commit(1, 'Change Track B', [edit(bId!, true)]));
      await applied(history.undo(ctx.nextUndoRequest(documentId, 2)));
      await applied(history.redo(ctx.nextRedoRequest(documentId, 3)));
      const both = audible();
      expect(
        (
          await commit(4, 'Move note and mute Master', [
            moveFirstNote(current(), 1),
            { mixer: { type: 'updateChannel', channelId: 'Master', patch: { muted: true } } },
          ])
        ).status,
      ).toBe('committed');
      expect(audible()).toEqual(both);
      await applied(
        commit(5, 'Restore Track B', [edit(bId!, false)]),
        flag === 'muted' ? [0, 1, 1] : [1, 0, 1],
      );
      engine.failureMode = 'stage-failure';
      expect(await commit(6, 'Failed Track B update', [edit(bId!, true)])).toMatchObject({
        runtimeOutcomes: [expect.objectContaining({ status: 'failed' })],
      });
      engine.failureMode = 'none';
      async function adopt(change: NonNullable<ReturnType<typeof owner.pending>>) {
        const currentRevision = session.read().revision;
        return banks.publish('timeline', catalog.signature, change.values, 1, {
          adoptWithScore: (entries) => engine.setChannels(entries),
          onApplied: () => {
            if (change.applied())
              reconciliation.confirmRuntimeScoreMixerGates(documentId, currentRevision, 1);
          },
        });
      }
      expect(await adopt(owner.pending()!)).toMatchObject({ ok: true });
      expect(audible()).toEqual(intent().values);
      expect(reconciliation.getOutcome('timeline')?.status).toBe('applied');

      // An independent edit can reach the bank before an older mixed Score finishes preparation.
      expect(
        (
          await commit(7, 'Move note and restore Track A', [
            moveFirstNote(current(), 1),
            edit(aId!, false),
          ])
        ).status,
      ).toBe('committed');
      const delayed = owner.pending()!;
      await applied(commit(8, 'Restore original Track A flag', [edit(aId!, true)]));
      expect(await adopt(delayed)).toMatchObject({ ok: true });
      expect(audible()).toEqual(intent().values);
    },
  );

  it('adopts a changed note and fixed mixer level exactly once on repair, undo and redo while independent writes and previews stay live (T077)', async () => {
    const data = createConvergenceProject();
    const session = new ProjectSession();
    session.replace(data, '/tmp/mixed-level.blue');
    const documentId = session.read().documentId!;
    const current = () => session.read().data!;
    const read = (revision: bigint) => {
      const prepared = prepareRuntimeScore(current());
      if (!prepared.eligible) throw new Error(prepared.reason);
      return { prepared, candidate: makeRuntimeScoreCandidate(prepared, revision, new Map()) };
    };
    const initial = read(1n);
    const level = current().getMixer().getMaster().getLevelParameter();
    syncCompiledRuntimeParameterNames(
      data.getArrangement(),
      data.getMixer(),
      initial.prepared.startup.parameters,
      data.getScore(),
    );
    const name = level.getCompilationVarName()!;
    const fixed = new RuntimeScoreFixedChannels(initial.candidate);
    const startLevel = initial.candidate.fixedChannels!.find((c) => c.name === name)!.value;
    const reports = vi.fn();
    let reject = true;
    let loseReply = false;
    let rejectDirect = false;
    let delayedAdoption: Promise<void> | undefined;
    const writes: unknown[] = [];
    const publisher = new RuntimeScorePublisher();
    publisher.start({
      documentId,
      revision: 1n,
      report: reports,
      prepare: (revision) => ({ ok: true, snapshot: read(revision).candidate }),
      submit: (candidate) =>
        fixed.publish(
          candidate,
          async (selected) => {
            if (reject) return { ok: false, message: 'Engine rejected the note revision' };
            if (delayedAdoption) await delayedAdoption;
            writes.push([
              selected.events[0]?.startBeat,
              selected.fixedChannels.filter((c) => c.name === name).map((c) => c.value),
            ]);
            return loseReply
              ? { ok: false, ambiguous: true, message: 'Reply lost' }
              : { ok: true, appliedRevision: selected.revision };
          },
          async () => 'applied',
        ),
    });
    const reconciliation = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit: (edit, gates, independent) => {
        if (!independent) publisher.onCommit(documentId, edit.revision, edit.label, gates);
      },
    });
    reconciliation.registerPerformance(
      'timeline',
      1,
      {
        async applyOperation(op) {
          if (rejectDirect) return { status: 'rejected', message: 'direct write failed' };
          if (op.kind === 'channel-value') writes.push(['live', op.value]);
          return { status: 'applied' };
        },
      },
      new Map([['Master::level', { kind: 'channel', channel: name }]]),
      { runtimeScoreOwned: true, fixedChannels: fixed },
    );
    const history = new ProjectHistory({ session, reconciliation });
    const ctx = new MockHistoryContext('level');
    const commit = (revision: number, label: string, patches: ProjectDocumentPatch[]) =>
      history.commit(ctx.nextCommitRequest(documentId, revision, label, patches));
    expect(
      (await commit(0, 'Move and lower', [moveFirstNote(current(), 1), mixerLevelPatch(-6)]))
        .status,
    ).toBe('committed');
    await vi.waitFor(() => expect(reports.mock.lastCall?.[1]?.kind).toBe('failed'));
    expect(writes).toEqual([]);
    reject = false;
    expect((await commit(1, 'Repair note', [moveFirstNote(current(), 1)])).status).toBe(
      'committed',
    );
    await vi.waitFor(() => expect(writes).toEqual([[2, [-6]]]));
    expect((await history.undo(ctx.nextUndoRequest(documentId, 2))).status).toBe('committed');
    expect((await history.undo(ctx.nextUndoRequest(documentId, 3))).status).toBe('committed');
    expect((await history.redo(ctx.nextRedoRequest(documentId, 4))).status).toBe('committed');
    await vi.waitFor(() =>
      expect(writes).toEqual([
        [2, [-6]],
        [1, []],
        [0, [startLevel]],
        [1, [-6]],
      ]),
    );
    expect((await commit(5, 'Adjust level', [mixerLevelPatch(-9)])).status).toBe('committed');
    expect(writes.at(-1)).toEqual(['live', -9]);
    expect(
      (
        await reconciliation.previewChannelValue({
          ownerKey: 'Master',
          parameterId: 'level',
          value: -3,
        })
      ).status,
    ).toBe('applied');
    expect(writes.at(-1)).toEqual(['live', -3]);
    expect((await commit(6, 'Move another note', [moveFirstNote(current(), 1)])).status).toBe(
      'committed',
    );
    await vi.waitFor(() => expect(writes.at(-1)).toEqual([2, []]));
    loseReply = true;
    expect(
      (
        await commit(7, 'Unconfirmed note and level', [
          moveFirstNote(current(), 1),
          mixerLevelPatch(-12),
        ])
      ).status,
    ).toBe('committed');
    await vi.waitFor(() => expect(reports.mock.lastCall?.[1]?.kind).toBe('failed'));
    expect(writes.at(-1)).toEqual([3, [-12]]);
    loseReply = false;
    expect((await history.undo(ctx.nextUndoRequest(documentId, 8))).status).toBe('committed');
    await vi.waitFor(() => expect(writes.at(-1)).toEqual([2, [-9]]));

    let finish!: () => void;
    delayedAdoption = new Promise<void>((resolve) => {
      finish = resolve;
    });
    expect(
      (await commit(9, 'Slow mixed edit', [moveFirstNote(current(), 1), mixerLevelPatch(-7)]))
        .status,
    ).toBe('committed');
    const later = commit(10, 'Raise the same fader', [mixerLevelPatch(-4)]);
    await vi.waitFor(() => expect(current().getMixer().getMaster().getLevel()).toBe(-4));
    expect(writes.at(-1)).toEqual([2, [-9]]);
    finish();
    expect((await later).status).toBe('committed');
    expect(writes.slice(-2)).toEqual([
      [3, [-7]],
      ['live', -4],
    ]);
    delayedAdoption = undefined;

    rejectDirect = true;
    expect((await commit(11, 'Rejected fader write', [mixerLevelPatch(-2)])).status).toBe(
      'committed',
    );
    rejectDirect = false;
    expect(
      (await commit(12, 'Repair fader with next note', [moveFirstNote(current(), 1)])).status,
    ).toBe('committed');
    await vi.waitFor(() => expect(writes.at(-1)).toEqual([4, [-2]]));
  });

  it('adopts a note amplitude and mixer gain together after an earlier live gain, including undo and redo (T093)', async () => {
    const data = createConvergenceProject();
    data.getMixer().getMaster().setLevel(1);
    const first = (data.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
    first.getNotes()[0]!.getFields()[0]!.setValue(0.25);
    const session = new ProjectSession();
    session.replace(data, '/tmp/queued-mixer.blue');
    const documentId = session.read().documentId!;
    const current = () => session.read().data!;
    const keys = new Map<string, bigint>();
    const read = (revision: bigint) => {
      const prepared = prepareRuntimeScore(current());
      if (!prepared.eligible) throw new Error(prepared.reason);
      return { prepared, candidate: makeRuntimeScoreCandidate(prepared, revision, keys) };
    };
    const initial = read(1n);
    syncCompiledRuntimeParameterNames(
      data.getArrangement(),
      data.getMixer(),
      initial.prepared.startup.parameters,
      data.getScore(),
    );
    const gain = data.getMixer().getMaster().getLevelParameter().getCompilationVarName()!;
    const fixed = new RuntimeScoreFixedChannels(initial.candidate);
    const publisher = new RuntimeScorePublisher();
    const products: number[] = [];
    let consumed!: () => void;
    const drained = new Promise<void>((resolve) => {
      consumed = resolve;
    });
    let activeGain = 1;
    const submitted = vi.fn();
    publisher.start({
      documentId,
      revision: 1n,
      report: vi.fn(),
      prepare: (revision) => ({ ok: true, snapshot: read(revision).candidate }),
      submit: (candidate) =>
        fixed.publish(
          candidate,
          async (selected) => {
            submitted(selected.fixedChannels);
            const changed = selected.fixedChannels.find((entry) => entry.name === gain);
            if (changed) {
              await drained;
              activeGain = changed.value;
            }
            products.push(selected.events[0]!.pfields[4]! * activeGain);
            return { ok: true, appliedRevision: selected.revision };
          },
          async () => 'applied',
        ),
    });
    const unrelated = vi.fn();
    const reconciliation = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit(edit, gates, independent) {
        if (!independent) publisher.onCommit(documentId, edit.revision, edit.label, gates);
      },
    });
    reconciliation.registerPerformance(
      'timeline',
      1,
      {
        async applyOperation(op) {
          if (op.kind !== 'channel-value') throw new Error(op.kind);
          if (op.channel === gain) {
            await fixed.writeLive([{ name: gain, value: op.value }], async () => ({
              ok: true,
              message: '',
            }));
          } else unrelated(op.value);
          return { status: 'applied' };
        },
      },
      new Map([['Master::level', { kind: 'channel', channel: gain }]]),
      { runtimeScoreOwned: true, fixedChannels: fixed },
    );
    const history = new ProjectHistory({ session, reconciliation });
    const ctx = new MockHistoryContext('queued-gain');
    expect(
      (
        await history.commit(
          ctx.nextCommitRequest(documentId, 0, 'Live gain', [mixerLevelPatch(0.25)]),
        )
      ).status,
    ).toBe('committed');
    const edit = moveFirstNote(current(), 0).score;
    if (edit?.type !== 'updateTypeSpecificEditor')
      throw new Error('Missing piano-roll edit target');
    const amplitude = {
      score: {
        ...edit,
        patch: {
          pianoRollNoteBatch: {
            operations: [{ kind: 'update', noteIndex: 0, note: { fieldValues: [0.5] } }],
          },
        },
      },
    };
    expect(
      (
        await history.commit(
          ctx.nextCommitRequest(documentId, 1, 'Note and gain', [amplitude, mixerLevelPatch(0.75)]),
        )
      ).status,
    ).toBe('committed');
    await vi.waitFor(() => expect(submitted).toHaveBeenCalledWith([{ name: gain, value: 0.75 }]));
    expect(products).toEqual([]);
    expect(
      (await reconciliation.previewChannelValue({ channel: 'unrelated', value: 0.8 })).status,
    ).toBe('applied');
    expect(unrelated).toHaveBeenCalledWith(0.8);
    activeGain = 0.25;
    consumed();
    await vi.waitFor(() => expect(products).toEqual([0.375]));
    expect((await history.undo(ctx.nextUndoRequest(documentId, 2))).status).toBe('committed');
    await vi.waitFor(() => expect(products).toEqual([0.375, 0.0625]));
    expect((await history.redo(ctx.nextRedoRequest(documentId, 3))).status).toBe('committed');
    await vi.waitFor(() => expect(products).toEqual([0.375, 0.0625, 0.375]));
  });

  it('preserves an admitted fader write as a dependency and fences only its channel on an uncertain reply (T093)', async () => {
    const body = {
      revision: 1n,
      endBeat: 4,
      tailSeconds: 0,
      events: [],
      tempo: [{ beat: 0, bpm: 60, linear: false }],
      automations: [],
      fixedChannels: [
        { name: 'gain', value: 1 },
        { name: 'pan', value: 0 },
      ],
    };
    const fixed = new RuntimeScoreFixedChannels(body);
    const queued = [{ name: 'gain', value: 0.25 }];
    const op = fixed.beginLive(queued, 2n);
    expect(await op.ready()).toBe(true);
    expect((await fixed.writeLive(queued, async () => ({ ok: true, message: '' }))).ok).toBe(true);
    op.applied('gain', 0.25);
    op.finish();
    const received: unknown[] = [];
    const publish = (revision: bigint, name: string, value: number) =>
      fixed.publish(
        { ...body, revision, fixedChannels: [{ name, value }] },
        async (candidate) => {
          received.push(candidate.fixedChannels);
          return { ok: true, appliedRevision: revision };
        },
        async () => 'applied',
      );
    await publish(3n, 'gain', 0.25);
    expect(received).toEqual([queued]);
    const lost = fixed.beginLive([{ name: 'gain', value: 0.5 }]);
    expect(await lost.ready()).toBe(true);
    await fixed.writeLive([{ name: 'gain', value: 0.5 }], async () => ({
      ok: false,
      message: 'reply lost',
      ambiguous: true,
    }));
    lost.finish();
    expect(await publish(5n, 'gain', 0.25)).toMatchObject({ ok: false });
    expect(await publish(6n, 'pan', 1)).toMatchObject({ ok: true });
    expect(received).toEqual([queued, [{ name: 'pan', value: 1 }]]);
  });

  it('publishes the effective fixed value when an envelope loses a point or is disabled', () => {
    const data = createConvergenceProject();
    const level = data.getMixer().getAllSourceChannels()[0]!.getLevelParameter();
    level.setAutomationEnabled(true);
    level.setPoints([
      { time: 0, value: 0 },
      { time: 1, value: 5 },
    ]);
    const layer = (data.getScore()[0] as PolyObject)[0]!;
    layer.getAutomationParameters().addParameterId(level.getUniqueId());
    let name: string | undefined;
    function curve() {
      const prepared = prepareRuntimeScore(data);
      if (!prepared.eligible) throw new Error(prepared.reason);
      const candidate = makeRuntimeScoreCandidate(prepared, 1n, new Map());
      name ??= candidate.automations.find((entry) => entry.enabled)?.name;
      return (
        candidate.automations.find((entry) => entry.name === name) ??
        candidate.fixedChannels?.find((entry) => entry.name === name)
      );
    }
    expect(curve()).toMatchObject({
      enabled: true,
      points: [
        { time: 0, value: 0 },
        { time: 1, value: 5 },
      ],
    });
    level.setPoints([{ time: 0, value: 0 }]);
    expect(curve()).toMatchObject({ value: 0 });
    level.setAutomationEnabled(false);
    level.setFixedValue(-9);
    expect(curve()).toMatchObject({ value: -9 });
  });

  it('accepts beat-0 automation, mixer fader/pan, and metadata edits under startupDependencySignature while rejecting orchestra changes (T044)', async () => {
    const data = createConvergenceProject();
    const layer = (data.getScore()[0] as PolyObject)[0]!;
    const sourceChannel = data.getMixer().getAllSourceChannels()[0]!;
    const levelParam = sourceChannel.getLevelParameter();
    levelParam.setAutomationEnabled(true);
    levelParam.setPoints([
      { time: 0, value: -3 },
      { time: 4, value: 0 },
    ]);
    layer.getAutomationParameters().addParameterId(levelParam.getUniqueId());

    const initial = prepareRuntimeScore(data, {
      getSourceIdentity: getRuntimeScoreSourceIdentity,
    });
    expect(initial.eligible).toBe(true);
    if (!initial.eligible) throw new Error(initial.reason);

    const publisher = new RuntimeScorePublisher();
    const reports: Array<{ revision: bigint; diagnostic?: { kind: string; reason: string } }> = [];
    const submittedRevisions: bigint[] = [];
    publisher.start({
      documentId: 'doc-t044',
      revision: 1n,
      prepare(nextRevision) {
        const prepared = prepareRuntimeScore(data, {
          getSourceIdentity: getRuntimeScoreSourceIdentity,
        });
        if (!prepared.eligible) {
          return { ok: false, reason: formatRuntimeScoreIneligibleReason(prepared.reason) };
        }
        if (prepared.startupDependencySignature !== initial.startupDependencySignature) {
          return {
            ok: false,
            reason: 'The orchestra or startup dependencies changed. Stop and play to apply them.',
          };
        }
        return { ok: true, snapshot: nextRevision };
      },
      submit: async (snapshot) => {
        submittedRevisions.push(snapshot);
        return { ok: true, appliedRevision: snapshot };
      },
      report: (revision, diagnostic) => {
        reports.push({ revision, diagnostic });
      },
    });

    // 1. Beat-0 automation edit changes init value in startup.csdText, not startupDependencySignature
    levelParam.setPoints([
      { time: 0, value: -9 },
      { time: 4, value: 2 },
    ]);
    publisher.onCommit('doc-t044', 1, 'Move beat-0 automation point');
    await vi.waitFor(() => expect(submittedRevisions).toEqual([2n]));
    expect(reports.at(-1)).toEqual({ revision: 2n, diagnostic: undefined });

    // 2. Mixer fader/pan edit keeps startupDependencySignature unchanged
    sourceChannel.setLevel(-6);
    sourceChannel.setPan(0.35);
    publisher.onCommit('doc-t044', 2, 'Adjust mixer fader and pan');
    await vi.waitFor(() => expect(submittedRevisions).toEqual([2n, 3n]));
    expect(reports.at(-1)).toEqual({ revision: 3n, diagnostic: undefined });

    // 3. Project metadata edit alters CSD comments without breaking startupDependencySignature
    data.getProjectProperties().title = 'Edited Title';
    data.getProjectProperties().author = 'Edited Author';
    publisher.onCommit('doc-t044', 3, 'Edit project metadata');
    await vi.waitFor(() => expect(submittedRevisions).toEqual([2n, 3n, 4n]));
    expect(reports.at(-1)).toEqual({ revision: 4n, diagnostic: undefined });

    // 4. Genuine startup-dependency change (ksmps) is rejected with stop/play guidance
    data.getProjectProperties().ksmps = '128';
    publisher.onCommit('doc-t044', 4, 'Change ksmps');
    await vi.waitFor(() =>
      expect(reports.at(-1)).toEqual({
        revision: 5n,
        diagnostic: {
          kind: 'failed',
          reason:
            'Change ksmps: The orchestra or startup dependencies changed. Stop and play to apply them.',
        },
      }),
    );
    expect(submittedRevisions).toEqual([2n, 3n, 4n]);
    publisher.stop();
  });

  it('coordinates runtimeScoreOwned timeline ownership without false restart-required or duplicate ops while preserving live scalars and Blue Live (T046)', async () => {
    const timelineOps: RuntimeWorkOperation[] = [];
    const blueLiveOps: RuntimeWorkOperation[] = [];
    const outcomes: ProjectRuntimeOutcome[] = [];
    const commits: Array<{ documentId: string; revision: number; label?: string; gates: string }> =
      [];

    const reconciliation = new ProjectRuntimeReconciliation({
      onRuntimeScoreCommit: (req, gates) =>
        commits.push({
          documentId: req.documentId,
          revision: req.revision,
          label: req.label,
          gates,
        }),
      onOutcome: (outcome) => outcomes.push(outcome),
      resolveMixerGates: () => ({ signature: TEST_GATE_SIGNATURE, values: [1, 0] }),
    });

    const timelineBindings = new Map<string, RuntimeBinding>([
      ['Master::level', { kind: 'channel', channel: 'gkMasterLevel' }],
      ['source::pan', { kind: 'channel', channel: 'gkSourcePan' }],
      ['mixer-gates::gates', { kind: 'mixer-gates', signature: TEST_GATE_SIGNATURE }],
      [
        'score::param-1',
        { kind: 'automation', supportsCreate: true, supportsUpdate: true, supportsDelete: true },
      ],
    ]);
    const blueLiveBindings = new Map<string, RuntimeBinding>([
      ['Master::level', { kind: 'channel', channel: 'gkLiveMasterLevel' }],
      ['mixer-gates::gates', { kind: 'mixer-gates', signature: TEST_GATE_SIGNATURE }],
    ]);

    reconciliation.registerPerformance(
      'timeline',
      1,
      {
        applyOperation: async (op) => {
          timelineOps.push(op);
          return { status: 'applied' };
        },
      },
      timelineBindings,
      { runtimeScoreOwned: true },
    );
    reconciliation.registerPerformance(
      'blueLive',
      1,
      {
        applyOperation: async (op) => {
          blueLiveOps.push(op);
          return { status: 'applied' };
        },
      },
      blueLiveBindings,
    );

    // 1. Score, track/layer audibility, automation, and transport edits produce zero timeline plans/ops/outcomes
    const ownedPatches: ProjectDocumentPatch[] = [
      { score: { type: 'addScoreObjects', groupId: 'g1', layerIndex: 0, objects: [] } as never },
      { score: { type: 'updateLayerState', groupId: 'g1', layerIndex: 0, patch: { muted: true } } },
      { score: { type: 'updateTrackLayerMuteSoloMode', mode: 'SOLO' } as never },
      {
        score: {
          type: 'setAutomationPoints',
          parameterId: 'param-1',
          points: [
            { time: 0, value: 0.2 },
            { time: 2, value: 0.8 },
          ],
        },
      },
      { score: { type: 'moveAutomationRange', layerId: 'l1' } as never },
      {
        transport: {
          renderStartTime: 2,
          renderEndTime: 8,
          loopRendering: true,
          tempoMapPatch: { type: 'updatePoint' } as never,
        },
      },
      {
        mixer: { type: 'updateChannel', channelId: 'source', patch: { muted: true, solo: false } },
      },
    ];
    const ownedOutcomes = await reconciliation.reconcileCommit({
      documentId: 'doc-t046',
      revision: 1,
      label: 'Edit score, audibility, automation, and transport',
      patches: ownedPatches,
    });
    expect(commits).toEqual([
      {
        documentId: 'doc-t046',
        revision: 1,
        label: 'Edit score, audibility, automation, and transport',
        gates: 'mixed',
      },
    ]);
    expect(timelineOps).toEqual([]);
    expect(ownedOutcomes.filter((o) => o.performanceKind === 'timeline')).toEqual([]);
    expect(outcomes.some((o) => o.performanceKind === 'timeline')).toBe(false);
    // Blue Live remains 100% independent and still processes its own bindings/restart-required work
    expect(blueLiveOps).toContainEqual(expect.objectContaining({ kind: 'mixer-gates' }));
    expect(ownedOutcomes.find((o) => o.performanceKind === 'blueLive')?.status).toBe(
      'restart-required',
    );

    // 2. Mixed mute + live fader/pan edit applies ONLY scalar channel writes on timeline (no mixer-gates)
    timelineOps.length = 0;
    blueLiveOps.length = 0;
    const mixedOutcomes = await reconciliation.reconcileCommit({
      documentId: 'doc-t046',
      revision: 2,
      label: 'Mute and adjust fader/pan',
      patches: [
        {
          mixer: { type: 'updateChannel', channelId: 'source', patch: { muted: false, pan: 0.4 } },
        },
        mixerLevelPatch(0.75),
      ],
    });
    expect(timelineOps).toEqual([
      {
        kind: 'channel-value',
        ownerKey: 'source',
        parameterId: 'pan',
        channel: 'gkSourcePan',
        value: 0.4,
      },
      {
        kind: 'channel-value',
        ownerKey: 'Master',
        parameterId: 'level',
        channel: 'gkMasterLevel',
        value: 0.75,
      },
    ]);
    expect(mixedOutcomes.find((o) => o.performanceKind === 'timeline')?.status).toBe('applied');
    expect(blueLiveOps.some((op) => op.kind === 'mixer-gates')).toBe(true);

    // 3. Track instrument / globalOrc edits still report restart-required on timeline
    const restartOutcomes = await reconciliation.reconcileCommit({
      documentId: 'doc-t046',
      revision: 3,
      label: 'Edit global orchestra',
      patches: [globalOrcPatch()],
    });
    expect(restartOutcomes.find((o) => o.performanceKind === 'timeline')?.status).toBe(
      'restart-required',
    );

    timelineOps.length = 0;
    await reconciliation.reconcileCommit({
      documentId: 'doc-t046',
      revision: 4,
      label: 'Mute Track',
      patches: [mixerMutePatch(true)],
    });
    expect(commits.at(-1)?.gates).toBe('only');
    expect(timelineOps).toEqual([expect.objectContaining({ kind: 'mixer-gates', values: [1, 0] })]);

    timelineOps.length = 0;
    await reconciliation.reconcileCommit({
      documentId: 'doc-t046',
      revision: 5,
      label: 'Replay mixed edit',
      patches: [
        {
          historyRuntimeWork: {
            capability: 'live',
            operations: [
              {
                kind: 'mixer-gates',
                ownerKey: 'mixer-gates',
                parameterId: 'gates',
                signature: '',
                values: [],
              },
            ],
            restartRequiredOwnerIds: [],
          },
        } as HistoryRuntimeWorkPatch,
        { transport: { renderEndTime: 4 } },
      ],
    });
    expect(commits.at(-1)?.gates).toBe('mixed');
    expect(timelineOps).toEqual([]);

    // 4. Stopping or re-registering timeline without runtimeScoreOwned clears ownership
    reconciliation.stopPerformance('timeline');
    reconciliation.registerPerformance(
      'timeline',
      2,
      {
        applyOperation: async (op) => {
          timelineOps.push(op);
          return { status: 'applied' };
        },
      },
      timelineBindings,
    );
    timelineOps.length = 0;
    const postStopOutcomes = await reconciliation.reconcileCommit({
      documentId: 'doc-t046',
      revision: 6,
      label: 'Move render start after stop',
      patches: [{ transport: { renderStartTime: 4 } }, mixerMutePatch(true)],
    });
    expect(postStopOutcomes.find((o) => o.performanceKind === 'timeline')?.status).toBe(
      'restart-required',
    );
    expect(timelineOps).toContainEqual(expect.objectContaining({ kind: 'mixer-gates' }));
  });

  it('restores an accepted gesture preview while a revision is awaiting adoption', async () => {
    const seeks: number[] = [];
    let applied!: (result: { ok: true; appliedRevision: bigint }) => void;
    const bridge = {
      getRuntimeScoreRevisionOutcome: vi.fn(),
      getRuntimeScoreCommandOutcome: vi.fn(),
      publishRuntimeScoreRevision: vi.fn(
        () =>
          new Promise<{ ok: true; appliedRevision: bigint }>((resolve) => {
            applied = resolve;
          }),
      ),
      runtimeScoreControl: vi.fn(async ({ positionBeat }: { positionBeat: number }) => {
        seeks.push(positionBeat);
        return { status: 'applied' as const };
      }),
      reportRuntimeScoreControlFailure: vi.fn(),
    };
    const controller = createRuntimeScoreSubmissionController({
      bridge,
      sessionId: 9,
      initialStartBeat: 0,
      isOwner: () => true,
      isStartCurrent: (beat) => session.read().data!.getRenderStartTime() === beat,
    });
    const session = new ProjectSession();
    session.replace(new BlueData(), null);
    const documentId = session.read().documentId!;
    const context = new MockHistoryContext('ruler');
    const owner = { gestureId: 'render-range', fieldId: 'transport' };
    const history = new ProjectHistory({
      session,
      reconciliation: new ProjectRuntimeReconciliation({
        onRuntimeScoreCommit: (commit) => {
          if (commit.gestureId === owner.gestureId)
            controller.onGestureStartBeat(
              commit.gestureId,
              session.read().data!.getRenderStartTime(),
              commit.patches.some((p) => p.transport?.renderStartTime !== undefined),
            );
        },
      }),
    });
    const begin = await history.commit(
      context.nextCommitRequest(
        documentId,
        0,
        'Select render range',
        [{ transport: { renderStartTime: 9 } }],
        { ...owner, phase: 'begin' },
      ),
    );
    expect(begin.status).toBe('committed');
    const pending = controller.submit(
      { candidate: { revision: 2n }, startBeat: 9, loop: null },
      () => true,
    );
    const cancel = await history.commit(
      context.nextCommitRequest(documentId, 1, 'Select render range', [], {
        ...owner,
        phase: 'cancel',
      }),
    );
    expect(cancel.status).toBe('committed');
    expect(session.read().data!.getRenderStartTime()).toBe(0);
    applied({ ok: true, appliedRevision: 2n });
    await pending;
    expect(seeks).toEqual([9, 0]);
  });

  it.each([
    'rollback-rejected',
    'forward-rejected',
    'rollback-lost',
    'loop-rollback-rejected',
  ] as const)(
    'confirms the audible ruler start after %s before reporting a covering edit applied (T082)',
    async (failure) => {
      const session = new ProjectSession();
      session.replace(new BlueData(), null);
      const documentId = session.read().documentId!;
      const canonical = () => session.read().data!.getRenderStartTime();
      const ctx = new MockHistoryContext('ruler-recovery');
      let audible = 0;
      let connected = true;
      let retained: 'unknown' | 'applied' = 'unknown';
      let failSeek = failure === 'forward-rejected';
      const lookup = vi.fn(async () => retained);
      const moves: number[] = [];
      const bridge = {
        getRuntimeScoreRevisionOutcome: vi.fn(),
        getRuntimeScoreCommandOutcome: lookup,
        reportRuntimeScoreControlFailure: vi.fn(),
        runtimeScoreControl: vi.fn(
          async (
            { positionBeat }: { positionBeat: number },
            unconfirmed?: (id: bigint) => void,
          ) => {
            if (failure === 'rollback-lost' && positionBeat === 0) {
              audible = positionBeat;
              moves.push(audible);
              unconfirmed?.(12n);
              return { status: 'unavailable' as const, reason: 'No acknowledgement' };
            }
            if (failSeek) return { status: 'rejected' as const, reason: 'Seek rejected' };
            moves.push(positionBeat);
            audible = positionBeat;
            return { status: 'applied' as const };
          },
        ),
        publishRuntimeScoreRevision: vi.fn(
          async (candidate: {
            revision: bigint;
            reanchorBeat?: number;
            loop?: { enabled: boolean };
          }) => {
            if (candidate.loop?.enabled && candidate.reanchorBeat !== undefined)
              throw new Error('Loop and reanchor are mutually exclusive');
            if (!connected) return { ok: false as const, message: 'Disconnected' };
            if (candidate.reanchorBeat !== undefined) {
              audible = candidate.reanchorBeat;
              moves.push(audible);
            }
            return { ok: true as const, appliedRevision: candidate.revision };
          },
        ),
      };
      const controller = createRuntimeScoreSubmissionController({
        bridge,
        initialStartBeat: 0,
        sessionId: 8,
        isOwner: () => true,
        isStartCurrent: (b) => canonical() === b,
      });
      const report = vi.fn();
      const publisher = new RuntimeScorePublisher();
      publisher.start({
        documentId,
        revision: 1n,
        report: (rev, diagnostic) => report(rev, diagnostic, audible),
        prepare: (revision) => ({
          ok: true,
          snapshot: {
            candidate: { revision },
            startBeat: canonical(),
            loop: failure === 'loop-rollback-rejected' ? { startBeat: 0, endBeat: 8 } : null,
          },
        }),
        submit: controller.submit,
      });
      const history = new ProjectHistory({
        session,
        reconciliation: new ProjectRuntimeReconciliation({
          onRuntimeScoreCommit: (edit, gates) => {
            if (edit.gestureId)
              controller.onGestureStartBeat(
                edit.gestureId,
                canonical(),
                edit.patches.some((p) => p.transport?.renderStartTime !== undefined),
              );
            publisher.onCommit(documentId, edit.revision, edit.label, gates);
          },
        }),
      });
      const gesture = { gestureId: 'ruler-a', fieldId: 'transport' };
      connected = failure !== 'forward-rejected';
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(documentId, 0, 'Ruler', [{ transport: { renderStartTime: 4 } }], {
              ...gesture,
              phase: 'begin',
            }),
          )
        ).status,
      ).toBe('committed');
      await vi.waitFor(() =>
        expect(report.mock.lastCall?.[1]?.kind).toBe(
          failure === 'forward-rejected' ? 'failed' : undefined,
        ),
      );
      expect(audible).toBe(failure === 'forward-rejected' ? 0 : 4);
      connected = false;
      failSeek = failure.endsWith('rollback-rejected');
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(documentId, 1, 'Ruler', [], { ...gesture, phase: 'cancel' }),
          )
        ).status,
      ).toBe('committed');
      expect(canonical()).toBe(0);
      await vi.waitFor(() => expect(report.mock.lastCall?.[1]?.kind).toBe('failed'));
      expect(audible).toBe(failure.endsWith('rollback-rejected') ? 4 : 0);
      connected = true;
      failSeek = false;
      retained = 'applied';
      expect(
        (
          await history.commit(
            ctx.nextCommitRequest(documentId, 2, 'Unrelated edit', [
              { transport: { renderEndTime: 12 } },
            ]),
          )
        ).status,
      ).toBe('committed');
      await vi.waitFor(() => expect(report).toHaveBeenLastCalledWith(4n, undefined, 0));
      expect(moves).toEqual(failure === 'forward-rejected' ? [] : [4, 0]);
      if (failure === 'rollback-lost')
        expect(lookup).toHaveBeenCalledWith(8, 12n, expect.objectContaining({ positionBeat: 0 }));
    },
  );

  it('preserves the original lookup identity when the same ruler gesture restates its unconfirmed target (T089)', async () => {
    const lookup = vi.fn(async () => 'applied' as const);
    const report = vi.fn();
    const control = vi.fn(async (_: { positionBeat: number }, uncertain?: (id: bigint) => void) => {
      uncertain?.(2n);
      return { status: 'unavailable' as const, reason: 'Seek reply lost' };
    });
    const controller = createRuntimeScoreSubmissionController({
      sessionId: 1,
      initialStartBeat: 0,
      isOwner: () => true,
      isStartCurrent: (beat) => beat === 4,
      bridge: {
        getRuntimeScoreCommandOutcome: lookup,
        getRuntimeScoreRevisionOutcome: vi.fn(),
        reportRuntimeScoreControlFailure: report,
        runtimeScoreControl: control,
        publishRuntimeScoreRevision: vi.fn(),
      },
    });
    controller.onGestureStartBeat('same-ruler', 4, true);
    await vi.waitFor(() => expect(report).toHaveBeenCalledWith(1, 'Seek reply lost'));
    controller.onGestureStartBeat('same-ruler', 4, true);
    await vi.waitFor(() =>
      expect(lookup).toHaveBeenCalledWith(1, 2n, expect.objectContaining({ positionBeat: 4 })),
    );
    expect(control).toHaveBeenCalledTimes(1);
  });

  it('fences seek 2 before reporting a cancelled ruler restored and publishing a covering note edit (T089)', async () => {
    const session = new ProjectSession();
    session.replace(createConvergenceProject(), null);
    const documentId = session.read().documentId!;
    const ctx = new MockHistoryContext('late-ruler');
    const start = () => session.read().data!.getRenderStartTime();
    let audible = 0;
    let delayedSeek: (() => void) | undefined;
    let cancelled = false;
    let fenced = false;
    let releaseFence!: () => void;
    const holdFence = new Promise<void>((resolve) => {
      releaseFence = resolve;
    });
    const reportControl = vi.fn();
    const lookup = vi.fn(async (_session: number, id: bigint, intent: unknown) => {
      expect(id).toBe(2n);
      if (!cancelled) return 'unknown' as const;
      if (intent === 'abandon') {
        await holdFence;
        fenced = true;
      }
      return 'not-applied' as const;
    });
    const bridge = {
      reportRuntimeScoreControlFailure: reportControl,
      getRuntimeScoreRevisionOutcome: vi.fn(),
      getRuntimeScoreCommandOutcome: lookup,
      runtimeScoreControl: vi.fn(
        async ({ positionBeat }: { positionBeat: number }, uncertain?: (id: bigint) => void) => {
          delayedSeek = () => {
            if (!fenced) audible = positionBeat;
          };
          uncertain?.(2n);
          return { status: 'unavailable' as const, reason: 'Seek outcome uncertain' };
        },
      ),
      publishRuntimeScoreRevision: vi.fn(
        async (candidate: { revision: bigint; note: number; reanchorBeat?: number }) => {
          if (candidate.reanchorBeat !== undefined) audible = candidate.reanchorBeat;
          return { ok: true as const, appliedRevision: candidate.revision };
        },
      ),
    };
    const controller = createRuntimeScoreSubmissionController({
      bridge,
      sessionId: 1,
      initialStartBeat: 0,
      isOwner: () => true,
      isStartCurrent: (beat) => beat === start(),
    });
    const reports = vi.fn();
    const publisher = new RuntimeScorePublisher();
    publisher.start({
      documentId,
      revision: 1n,
      report: reports,
      prepare: (revision) => {
        const roll = (session.read().data!.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
        return {
          ok: true,
          snapshot: {
            candidate: { revision, note: roll.getNotes()[0]!.getStart() },
            startBeat: start(),
            loop: null,
          },
        };
      },
      submit: controller.submit,
    });
    const history = new ProjectHistory({
      session,
      reconciliation: new ProjectRuntimeReconciliation({
        onRuntimeScoreCommit(edit, gates) {
          if (edit.gestureId)
            controller.onGestureStartBeat(
              edit.gestureId,
              start(),
              edit.patches.some((p) => p.transport?.renderStartTime !== undefined),
            );
          publisher.onCommit(documentId, edit.revision, edit.label, gates);
        },
      }),
    });
    const gesture = { gestureId: 'ruler', fieldId: 'transport' };
    expect(
      (
        await history.commit(
          ctx.nextCommitRequest(
            documentId,
            0,
            'Move ruler',
            [{ transport: { renderStartTime: 4 } }],
            { ...gesture, phase: 'begin' },
          ),
        )
      ).status,
    ).toBe('committed');
    await vi.waitFor(() => expect(reports.mock.lastCall?.[1]?.kind).toBe('failed'));
    cancelled = true;
    expect(
      (
        await history.commit(
          ctx.nextCommitRequest(documentId, 1, 'Cancel ruler', [], { ...gesture, phase: 'cancel' }),
        )
      ).status,
    ).toBe('committed');
    expect(start()).toBe(0);
    expect(
      (
        await history.commit(
          ctx.nextCommitRequest(documentId, 2, 'Move note', [
            moveFirstNote(session.read().data!, 1),
          ]),
        )
      ).status,
    ).toBe('committed');
    expect(reportControl).not.toHaveBeenCalledWith(1, undefined, 'Seek outcome uncertain');
    releaseFence();
    await vi.waitFor(() => expect(reports).toHaveBeenLastCalledWith(4n));
    expect(bridge.publishRuntimeScoreRevision.mock.lastCall?.[0]).toMatchObject({
      revision: 4n,
      note: 1,
    });
    delayedSeek!();
    expect(audible).toBe(0);
    expect(fenced).toBe(true);
    expect(reportControl).toHaveBeenCalledWith(1, undefined, 'Seek outcome uncertain');
  });

  it.each([true, false])(
    'fences stale seek recovery when a newer gesture arrives, owner current %s (T082)',
    async (sameSession) => {
      let owner = true;
      let start = 4;
      const moves: number[] = [];
      let lookedUp!: () => void;
      let release!: (result: 'applied') => void;
      const reached = new Promise<void>((resolve) => {
        lookedUp = resolve;
      });
      const retained = new Promise<'applied'>((resolve) => {
        release = resolve;
      });
      const publish = vi.fn(async (candidate: { revision: bigint }) => ({
        ok: true as const,
        appliedRevision: candidate.revision,
      }));
      const bridge = {
        getRuntimeScoreRevisionOutcome: vi.fn(),
        getRuntimeScoreCommandOutcome: () => {
          lookedUp();
          return retained;
        },
        reportRuntimeScoreControlFailure: vi.fn(),
        publishRuntimeScoreRevision: publish,
        runtimeScoreControl: vi.fn(
          async ({ positionBeat }: { positionBeat: number }, remember?: (id: bigint) => void) => {
            moves.push(positionBeat);
            if (positionBeat === 4) {
              remember?.(7n);
              return { status: 'unavailable' as const, reason: 'lost reply' };
            }
            return { status: 'applied' as const };
          },
        ),
      };
      const controller = createRuntimeScoreSubmissionController({
        bridge,
        sessionId: 1,
        initialStartBeat: 0,
        isOwner: () => owner,
        isStartCurrent: (b) => b === start,
      });
      controller.onGestureStartBeat('first', 4, true);
      const stale = controller.submit(
        { candidate: { revision: 2n }, startBeat: 4, loop: null },
        () => true,
      );
      await reached;
      start = 8;
      controller.onGestureStartBeat('newer', 8, true);
      owner = sameSession;
      release('applied');
      expect((await stale).ok).toBe(false);
      expect(publish).not.toHaveBeenCalled();
      await vi.waitFor(() => expect(moves).toEqual(sameSession ? [4, 8] : [4]));
    },
  );

  it.each([false, true])(
    'restores the ruler after an earlier sent reanchor, ambiguous reply %s (T082)',
    async (ambiguous) => {
      let start = 4;
      let audible = 0;
      let release!: () => void;
      const inFlight = new Promise<void>((resolve) => {
        release = resolve;
      });
      const seek = vi.fn(async ({ positionBeat }: { positionBeat: number }) => {
        audible = positionBeat;
        return { status: 'applied' as const };
      });
      const lookup = vi.fn(async () => 'applied' as const);
      const bridge = {
        runtimeScoreControl: seek,
        getRuntimeScoreRevisionOutcome: lookup,
        getRuntimeScoreCommandOutcome: vi.fn(),
        reportRuntimeScoreControlFailure: vi.fn(),
        publishRuntimeScoreRevision: vi.fn(
          async (candidate: { revision: bigint; reanchorBeat?: number }) => {
            if (candidate.reanchorBeat !== undefined) {
              await inFlight;
              audible = candidate.reanchorBeat;
            }
            return candidate.revision === 2n && ambiguous
              ? { ok: false as const, ambiguous: true as const, message: 'Reply lost' }
              : { ok: true as const, appliedRevision: candidate.revision };
          },
        ),
      };
      const controller = createRuntimeScoreSubmissionController({
        bridge,
        sessionId: 3,
        initialStartBeat: 0,
        isOwner: () => true,
        isStartCurrent: (b) => b === start,
      });
      const old = controller.submit(
        { candidate: { revision: 2n }, startBeat: 4, loop: null },
        () => true,
      );
      start = 0;
      controller.onGestureStartBeat('new-ruler', 0, true);
      release();
      await old;
      expect(
        (
          await controller.submit(
            { candidate: { revision: 3n }, startBeat: 0, loop: null },
            () => true,
          )
        ).ok,
      ).toBe(true);
      expect(audible).toBe(0);
      expect(seek).toHaveBeenCalledTimes(1);
      expect(lookup).toHaveBeenCalledTimes(ambiguous ? 1 : 0);
    },
  );

  it('discards an older mixed Score start held behind a bank switch when a gesture takes the cursor', async () => {
    let canonicalStart = 4;
    const publish = vi.fn(async (candidate: { revision: bigint; reanchorBeat?: number }) => ({
      ok: true as const,
      appliedRevision: candidate.revision,
    }));
    const seek = vi.fn(async () => ({ status: 'applied' as const }));
    const controller = createRuntimeScoreSubmissionController({
      bridge: {
        publishRuntimeScoreRevision: publish,
        getRuntimeScoreRevisionOutcome: vi.fn(),
        getRuntimeScoreCommandOutcome: vi.fn(),
        runtimeScoreControl: seek,
        reportRuntimeScoreControlFailure: vi.fn(),
      },
      initialStartBeat: 0,
      sessionId: 1,
      isOwner: () => true,
      isStartCurrent: (beat) => beat === canonicalStart,
    });
    const engine = new FakeMixerGateEngine();
    const gates = new MixerGatePublisher(engine);
    gates.setBindings('timeline', createTestGateCatalog(1));
    let release!: () => void;
    const occupied = new Promise<void>((resolve) => {
      release = resolve;
    });
    const earlier = gates.publish('timeline', TEST_GATE_SIGNATURE, [1], undefined, {
      adoptWithScore: async () => {
        await occupied;
        engine.appliedToken = 1;
        return { ok: true };
      },
    });
    const mixed = gates.publish('timeline', TEST_GATE_SIGNATURE, [0], undefined, {
      adoptWithScore: async () => {
        const result = await controller.submit(
          { candidate: { revision: 2n }, startBeat: 4, loop: null },
          () => true,
        );
        if (result.ok) engine.appliedToken = 2;
        return result;
      },
    });
    canonicalStart = 9;
    controller.onGestureStartBeat('ruler', canonicalStart, true);
    release();
    expect((await earlier).ok).toBe(true);
    expect((await mixed).ok).toBe(false);
    expect(publish).not.toHaveBeenCalled();
    expect(
      (
        await controller.submit(
          { candidate: { revision: 3n }, startBeat: canonicalStart, loop: null },
          () => true,
        )
      ).ok,
    ).toBe(true);
    expect(publish.mock.lastCall?.[0].reanchorBeat).toBeUndefined();
    expect(seek).toHaveBeenCalledExactlyOnceWith(
      { sessionId: 1, type: 'seek', positionBeat: 9 },
      expect.any(Function),
    );
  });

  it('keeps the audible revision when a live render end cuts a tempo ramp, then recovers on undo (T097)', async () => {
    const data = createConvergenceProject();
    const tempo = data.getScore().getTimeContext().getTempoMap();
    tempo.setEnabled(true);
    tempo.setTempoPoint(0, 0, 60, CurveType.LINEAR);
    tempo.setTempoPoint(1, 4, 120, CurveType.CONSTANT);
    const roll = (data.getScore()[0] as PolyObject)[0]![0] as PianoRoll;
    roll.getNotes()[0]!.setStart(1);
    data.setRenderEndTime(4.5);
    const session = new ProjectSession();
    session.replace(data, null);
    const documentId = session.read().documentId!;
    const prepare = (revision: bigint) => {
      const score = prepareRuntimeScore(session.read().data!);
      return score.eligible
        ? { ok: true as const, snapshot: { revision, endBeat: score.endBeat } }
        : { ok: false as const, reason: formatRuntimeScoreIneligibleReason(score.reason) };
    };
    const startup = prepare(1n);
    if (!startup.ok) throw new Error(startup.reason);
    let audible = startup.snapshot;
    const submit = vi.fn(async (snapshot: typeof audible) => {
      audible = snapshot;
      return { ok: true as const, appliedRevision: snapshot.revision };
    });
    const report = vi.fn();
    const publisher = new RuntimeScorePublisher();
    publisher.start({ documentId, revision: 1n, prepare, submit, report });
    const history = new ProjectHistory({
      session,
      reconciliation: new ProjectRuntimeReconciliation({
        onRuntimeScoreCommit: (edit) =>
          publisher.onCommit(edit.documentId, edit.revision, edit.label),
      }),
    });
    const ctx = new MockHistoryContext('render-range');
    const change = await history.commit(
      ctx.nextCommitRequest(documentId, 0, 'Shorten render range', [
        { transport: { renderEndTime: 2 } },
      ]),
    );
    expect(change.status).toBe('committed');
    expect(session.read().data!.getRenderEndTime()).toBe(2);
    await vi.waitFor(() =>
      expect(report).toHaveBeenLastCalledWith(2n, {
        kind: 'failed',
        reason: expect.stringMatching(/shorten render range:.*ramp.*stop and play/i),
      }),
    );
    expect(submit).not.toHaveBeenCalled();
    expect(audible).toEqual({ revision: 1n, endBeat: 4.5 });
    expect((await history.undo(ctx.nextUndoRequest(documentId, 1))).status).toBe('committed');
    await vi.waitFor(() => expect(report).toHaveBeenLastCalledWith(3n));
    expect(submit).toHaveBeenCalledTimes(1);
    expect(audible).toEqual({ revision: 3n, endBeat: 4.5 });
    publisher.stop();
  });

  it('retains a rejected note and render-start move through covering, undo and redo revisions', async () => {
    const session = new ProjectSession();
    session.replace(createConvergenceProject(), null);
    const documentId = session.read().documentId!;
    type Candidate = { revision: bigint; note: number; reanchorBeat?: number };
    const publish = vi.fn(async (candidate: Candidate) =>
      candidate.revision === 2n
        ? { ok: false as const, message: 'capacity' }
        : { ok: true as const, appliedRevision: candidate.revision },
    );
    const runtimeScoreControl = vi.fn();
    const controller = createRuntimeScoreSubmissionController({
      bridge: {
        publishRuntimeScoreRevision: publish,
        runtimeScoreControl,
        getRuntimeScoreRevisionOutcome: vi.fn(),
        getRuntimeScoreCommandOutcome: vi.fn(),
        reportRuntimeScoreControlFailure: vi.fn(),
      },
      sessionId: 1,
      initialStartBeat: 0,
      isOwner: () => true,
      isStartCurrent: (beat) => session.read().data!.getRenderStartTime() === beat,
    });
    const publisher = new RuntimeScorePublisher();
    const report = vi.fn();
    publisher.start({
      documentId,
      revision: 1n,
      report,
      prepare(revision) {
        const data = session.read().data!;
        const score = prepareRuntimeScore(data, {
          getSourceIdentity: getRuntimeScoreSourceIdentity,
        });
        if (!score.eligible) return { ok: false, reason: score.reason };
        return {
          ok: true,
          snapshot: {
            candidate: { revision, note: score.events[0]!.startBeat },
            startBeat: score.startBeat,
            loop: null,
          },
        };
      },
      submit: controller.submit,
    });
    const ctx = new MockHistoryContext('note-editor');
    const history = new ProjectHistory({
      session,
      reconciliation: new ProjectRuntimeReconciliation({
        onRuntimeScoreCommit(edit) {
          if (edit.gestureId)
            controller.onGestureStartBeat(
              edit.gestureId,
              session.read().data!.getRenderStartTime(),
              edit.patches.some((patch) => patch.transport?.renderStartTime !== undefined),
            );
          publisher.onCommit(documentId, edit.revision, edit.label);
        },
      }),
    });
    const check = async (revision: bigint, note: number, reanchorBeat?: number) => {
      await vi.waitFor(() => expect(report.mock.lastCall?.[0]).toBe(revision));
      await vi.waitFor(() =>
        expect(report.mock.lastCall?.[1]?.kind).toBe(revision === 2n ? 'failed' : undefined),
      );
      expect(publish.mock.lastCall?.[0]).toEqual({
        revision,
        note,
        loop: { enabled: false, startBeat: 0, endBeat: 0 },
        ...(reanchorBeat !== undefined ? { reanchorBeat } : {}),
      });
    };
    const move = await history.commit(
      ctx.nextCommitRequest(
        documentId,
        0,
        'Move note and start',
        [moveFirstNote(session.read().data!, 4), { transport: { renderStartTime: 4 } }],
        { gestureId: 'note-and-start', phase: 'single' },
      ),
    );
    expect(move.status).toBe('committed');
    await check(2n, 4, 4);
    const cover = await history.commit(
      ctx.nextCommitRequest(documentId, 1, 'Extend range', [{ transport: { renderEndTime: 12 } }]),
    );
    expect(cover.status).toBe('committed');
    await check(3n, 4, 4);
    expect((await history.undo(ctx.nextUndoRequest(documentId, 2))).status).toBe('committed');
    await check(4n, 4);
    expect((await history.undo(ctx.nextUndoRequest(documentId, 3))).status).toBe('committed');
    await check(5n, 0, 0);
    expect((await history.redo(ctx.nextRedoRequest(documentId, 4))).status).toBe('committed');
    await check(6n, 4, 4);
    expect(runtimeScoreControl).not.toHaveBeenCalled();
  });

  it.each([
    ['applied', 4, undefined],
    ['applied', 0, 0],
    ['not-applied', 4, 4],
    ['not-applied', 0, undefined],
  ] as const)(
    'resolves an ambiguous start change (%s) before publishing beat %s',
    async (outcome, startBeat, expected) => {
      const lookup = vi
        .fn<
          (sessionId: number, revision: bigint) => Promise<'applied' | 'not-applied' | 'unknown'>
        >()
        .mockResolvedValueOnce('unknown')
        .mockResolvedValueOnce(outcome);
      const publish = vi.fn(async (candidate: { revision: bigint; reanchorBeat?: number }) =>
        candidate.revision === 2n
          ? { ok: false as const, ambiguous: true as const, message: 'lost reply' }
          : { ok: true as const, appliedRevision: candidate.revision },
      );
      const controller = createRuntimeScoreSubmissionController({
        bridge: {
          publishRuntimeScoreRevision: publish,
          getRuntimeScoreRevisionOutcome: lookup,
          getRuntimeScoreCommandOutcome: vi.fn(),
          runtimeScoreControl: vi.fn(),
          reportRuntimeScoreControlFailure: vi.fn(),
        },
        initialStartBeat: 0,
        sessionId: 1,
        isOwner: () => true,
        isStartCurrent: () => true,
      });
      const submit = (revision: bigint, beat: number) =>
        controller.submit({ candidate: { revision }, startBeat: beat, loop: null }, () => true);
      expect((await submit(2n, 4)).ok).toBe(false);
      expect((await submit(3n, startBeat)).ok).toBe(false);
      expect(publish).toHaveBeenCalledTimes(1);
      expect((await submit(4n, startBeat)).ok).toBe(true);
      expect(lookup.mock.calls).toEqual([
        [1, 2n],
        [1, 2n],
      ]);
      expect(publish.mock.lastCall?.[0].reanchorBeat).toBe(expected);
    },
  );

  it('publishes the end and loop in one candidate through commit, undo and redo', async () => {
    const publishRuntimeScoreRevision = vi.fn(
      async (candidate: { revision: bigint; endBeat: number }) => ({
        ok: true as const,
        appliedRevision: candidate.revision,
      }),
    );
    const runtimeScoreControl = vi.fn();
    const controller = createRuntimeScoreSubmissionController({
      bridge: {
        publishRuntimeScoreRevision,
        getRuntimeScoreRevisionOutcome: vi.fn(),
        getRuntimeScoreCommandOutcome: vi.fn(),
        runtimeScoreControl,
        reportRuntimeScoreControlFailure: vi.fn(),
      },
      sessionId: 9,
      initialStartBeat: 0,
      isOwner: () => true,
      isStartCurrent: () => true,
    });
    for (const [index, enabled] of [true, false, true].entries()) {
      const revision = BigInt(index + 2);
      const endBeat = enabled ? 4 : 12;
      await controller.submit(
        {
          candidate: { revision, endBeat },
          startBeat: 0,
          loop: enabled ? { startBeat: 0, endBeat: 4 } : null,
        },
        () => true,
      );
      expect(publishRuntimeScoreRevision).toHaveBeenLastCalledWith(
        {
          revision,
          endBeat,
          loop: { enabled, startBeat: 0, endBeat: enabled ? 4 : 0 },
        },
        expect.any(Function),
      );
    }
    // An immediate wrap at adoption already dispatches the new start once.
    await controller.submit(
      { candidate: { revision: 5n, endBeat: 3 }, startBeat: 1, loop: { startBeat: 1, endBeat: 3 } },
      () => true,
    );
    expect(runtimeScoreControl).not.toHaveBeenCalled();
  });

  it('keeps mixed gate intent through a failed preparation across independent gate commits until a covering Score', async () => {
    const publisher = new RuntimeScorePublisher();
    const reports: unknown[] = [];
    const submitted: boolean[] = [];
    let fail = true;
    publisher.start({
      documentId: 'doc',
      revision: 1n,
      prepare: (revision) =>
        fail ? { ok: false, reason: 'ineligible' } : { ok: true, snapshot: revision },
      submit: async (revision, _current, _label, withGates) => {
        submitted.push(withGates);
        return { ok: true, appliedRevision: revision };
      },
      report: (revision, diagnostic) => {
        reports.push([revision, diagnostic]);
      },
    });
    publisher.onCommit('doc', 1, 'mixed edit', 'mixed');
    await vi.waitFor(() => expect(reports.at(-1)).toMatchObject([2n, { kind: 'failed' }]));
    fail = false;
    publisher.onCommit('doc', 2, 'covering edit');
    await vi.waitFor(() => expect(submitted).toEqual([true]));
    fail = true;
    publisher.onCommit('doc', 3, 'second mixed edit', 'mixed');
    await vi.waitFor(() => expect(reports.at(-1)).toMatchObject([4n, { kind: 'failed' }]));
    const editFailure = reports.at(-1);
    publisher.onCommit('doc', 4, 'mute', 'only');
    expect(reports.at(-1)).toBe(editFailure);
    fail = false;
    publisher.onCommit('doc', 5, 'repair');
    await vi.waitFor(() => expect(submitted).toEqual([true, true]));
  });

  it('propagates semantic labels and active-session stop/play guidance into pending and failed diagnostics (T052)', async () => {
    const publisher = new RuntimeScorePublisher();
    const outcomes: Array<{ revision: bigint; diagnostic?: { kind: string; reason: string } }> = [];
    publisher.start({
      documentId: 'doc-t052',
      revision: 1n,
      prepare: () => ({
        ok: false,
        reason: formatRuntimeScoreIneligibleReason(
          'Runtime Score currently qualifies PianoRoll objects.',
        ),
      }),
      submit: async () => ({ ok: true, appliedRevision: 2n }),
      report: (revision, diagnostic) => outcomes.push({ revision, diagnostic }),
    });

    publisher.onCommit('doc-t052', 1, 'Add GenericScore');
    await vi.waitFor(() => expect(outcomes).toHaveLength(2));
    expect(outcomes[0]).toEqual({
      revision: 2n,
      diagnostic: { kind: 'pending', reason: 'Preparing Add GenericScore' },
    });
    expect(outcomes[1]).toEqual({
      revision: 2n,
      diagnostic: {
        kind: 'failed',
        reason:
          'Add GenericScore: Runtime Score currently qualifies PianoRoll objects. Stop and play to apply.',
      },
    });
    publisher.stop();
  });
});
