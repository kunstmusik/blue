import { describe, expect, it } from 'vite-plus/test';
import { makeLiveOrchestraFixture } from '../blue-data/live-orchestra-test-fixtures';
import { GenericScore } from '../sound-objects/generic-score';
import { TimeBehavior } from '../sound-objects/time-behavior';
import { TimeDuration } from '../time/time-duration';
import { prepareSharedScore } from '../score/runtime-score';
import { clipStartupFromScore } from './clips-test-fixtures';
import { prepareClipPlayback, prepareClipPlaybackAsync } from './clip-playback';

describe('Clips with live Orchestra definitions', () => {
  it('uses an already accepted Track instrument when an assignable note has no current fallback', async () => {
    const { data, group, drumTrack, drumClipId, sceneId } = makeLiveOrchestraFixture({
      includeLead: false,
    });
    const startup = prepareSharedScore(data, {
      liveOrchestra: { coldSources: true, coldTrackSources: true },
    });
    if (!startup.eligible) throw new Error(startup.reason);
    const dormant = startup.startup.liveOrchestra!.definitions.filter((d) => d.dormant);
    const coldSources = dormant.flatMap((d) =>
      d.owner.kind === 'arrangement' ? [d.publicId] : [],
    );
    const coldTrackSources = new Map(
      dormant.flatMap((d) =>
        d.owner.kind === 'track' ? [[d.owner.trackId, d.publicId] as const] : [],
      ),
    );
    const trackId = drumTrack.getUniqueId();
    const target = coldTrackSources.get(trackId)!;
    const acceptedTrackTargets = new Map([[trackId, target]]);
    const placement = new GenericScore();
    placement.setTimeBehavior(TimeBehavior.NONE);
    placement.setSubjectiveDuration(TimeDuration.beats(1));
    placement.setScoreText('i314.125 0 0.25 0.25');
    drumTrack.push(placement);
    data.getClips().setCell(sceneId, {
      kind: 'clip',
      mode: 'loop',
      groupId: group.getUniqueId(),
      trackId,
      id: drumClipId,
      item: placement.deepCopy(),
    });
    const noOverlay = { coldSources, coldTrackSources };
    const withOverlay = { ...noOverlay, acceptedTrackTargets };
    expect(prepareSharedScore(data, { liveOrchestra: noOverlay })).toMatchObject({
      eligible: false,
    });
    const score = prepareSharedScore(data, { liveOrchestra: withOverlay });
    if (!score.eligible) throw new Error(score.reason);
    expect(score.events).toContainEqual(
      expect.objectContaining({
        pfields: [target + 0.125, 0, 0.25, 0.25],
        trackTarget: { originalP1: '314.125', assignable: true },
      }),
    );
    const clipped = await prepareClipPlaybackAsync(
      data,
      [{ sceneId, clipId: drumClipId }],
      { liveOrchestra: withOverlay, sharedOrchestra: true },
      undefined,
      undefined,
      clipStartupFromScore(startup),
    );
    if (!clipped.eligible) throw new Error(clipped.reason);
    expect(clipped.clips[0]!.events).toMatchObject([
      {
        pfields: [target + 0.125, 0, 0.25, 0.25],
        trackTarget: { originalP1: '314.125', assignable: true },
      },
    ]);
  });

  it('retains the original fractional p1 in an assignable embedded Track cycle', () => {
    const { data, leadTrack, lead, sceneId, leadClipId } = makeLiveOrchestraFixture();
    leadTrack.setInstrument(lead.deepCopy());
    const first = prepareClipPlayback(data, [{ sceneId, clipId: leadClipId }], {
      liveOrchestra: {},
    });
    if (!first.eligible) throw new Error(first.reason);
    expect(first.clips[0]).toMatchObject({
      loop: true,
      events: [
        {
          pfields: [3.125, 0, expect.any(Number), 311, 0.3125],
          trackTarget: { originalP1: '2.125', assignable: true },
        },
        {
          pfields: [3.125, expect.any(Number), expect.any(Number), 349, 0.1875],
          trackTarget: { originalP1: '2.125', assignable: true },
        },
      ],
    });
  });

  it('admits a formerly absent target in launch preparation only once the running layout accepts it', async () => {
    const { data, drumTrack, group, sceneId, drumClipId } = makeLiveOrchestraFixture({
      includeLead: false,
    });
    const startup = prepareSharedScore(data, { liveOrchestra: { coldSources: true } });
    if (!startup.eligible) throw new Error(startup.reason);
    const coldSources = startup.startup
      .liveOrchestra!.definitions.filter(({ dormant }) => dormant)
      .map(({ publicId }) => publicId);
    const newTarget = coldSources[0]!;
    const placement = new GenericScore();
    placement.setTimeBehavior(TimeBehavior.NONE);
    placement.setSubjectiveDuration(TimeDuration.beats(1));
    placement.setScoreText(`i${newTarget}.125 0 0.25 0.25`);
    data.getClips().setCell(sceneId, {
      kind: 'clip',
      mode: 'loop',
      groupId: group.getUniqueId(),
      trackId: drumTrack.getUniqueId(),
      id: drumClipId,
      item: placement,
    });
    const compiled = clipStartupFromScore(startup);
    const launch = (acceptedColdPublicIds?: ReadonlySet<number>) =>
      prepareClipPlaybackAsync(
        data,
        [{ sceneId, clipId: drumClipId }],
        { sharedOrchestra: true, liveOrchestra: { coldSources, acceptedColdPublicIds } },
        undefined,
        undefined,
        compiled,
      );
    expect(await launch()).toMatchObject({ eligible: false, reason: /enabled Arrangement/ });
    const accepted = await launch(new Set([newTarget]));
    if (!accepted.eligible) throw new Error(accepted.reason);
    expect(accepted.startupDependencySignature).toBe(startup.startupDependencySignature);
    expect(accepted.clips[0]!.events[0]).toMatchObject({
      pfields: [newTarget + 0.125, 0, 0.25, 0.25],
      trackTarget: { originalP1: `${newTarget}.125`, assignable: true },
    });
  });
});
