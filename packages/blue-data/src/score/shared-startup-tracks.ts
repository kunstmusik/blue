import type { BlueData } from '../blue-data';
import { Channel } from '../mixer/channel';
import {
  DEFAULT_DUAL_PAN_LEFT,
  DEFAULT_DUAL_PAN_RIGHT,
  DEFAULT_PAN,
  DEFAULT_PAN_WIDTH,
  DEFAULT_STEREO_PAN_MODE,
} from '../mixer/channel-pan';
import { AudioClip } from './audio/audio-clip';
import { TrackLayerGroup } from './track/track-layer-group';

function isNeutral(channel: Channel): boolean {
  return (
    channel.getOutChannel() === Channel.MASTER &&
    !channel.isMuted() &&
    !channel.isSolo() &&
    channel.getVolume() === 1 &&
    channel.getLevel() === 0 &&
    channel.getPan() === DEFAULT_PAN &&
    channel.getStereoPanMode() === DEFAULT_STEREO_PAN_MODE &&
    channel.getPanWidth() === DEFAULT_PAN_WIDTH &&
    channel.getDualPanLeft() === DEFAULT_DUAL_PAN_LEFT &&
    channel.getDualPanRight() === DEFAULT_DUAL_PAN_RIGHT &&
    !channel.getEffectsChain().length &&
    !channel.getPreEffects().length &&
    !channel.getPostEffects().length &&
    (
      [
        [channel.getLevelParameter(), 0],
        [channel.getPanParameter(), DEFAULT_PAN],
        [channel.getPanWidthParameter(), DEFAULT_PAN_WIDTH],
        [channel.getDualPanLeftParameter(), DEFAULT_DUAL_PAN_LEFT],
        [channel.getDualPanRightParameter(), DEFAULT_DUAL_PAN_RIGHT],
      ] as const
    ).every(
      ([parameter, value]) =>
        !parameter.isAutomationEnabled() && parameter.getFixedValue() === value,
    )
  );
}

/** Applies only to a detached compile snapshot against an existing shared host. */
export function retainSharedStartupTracks(
  data: BlueData,
  snapshot: BlueData,
  startup: readonly string[],
): boolean {
  const fixed = new Set(startup);
  if (fixed.size !== startup.length || startup.some((id) => !id.trim())) {
    throw new Error('Shared playback needs a unique startup Track inventory.');
  }
  const extra = new Set<string>();
  for (const group of data.getScore()) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group) {
      const id = track.getUniqueId();
      if (fixed.has(id)) continue;
      if (track.getInstrument() || track.some((item) => item instanceof AudioClip)) {
        throw new Error('Reopen audio to use a newly added Track instrument or audio reader.');
      }
      extra.add(id);
    }
  }
  if (!extra.size) return false;
  for (const scene of data.getClips().scenes) {
    if (
      scene.cells.some(
        (cell) => extra.has(cell.trackId) && cell.kind === 'clip' && cell.item instanceof AudioClip,
      )
    ) {
      throw new Error('Reopen audio to use a newly added Track audio reader.');
    }
  }
  const mixer = snapshot.getMixer();
  if (!mixer.isEnabled()) return false;
  const arrangementIds = new Set(
    data
      .getArrangement()
      .getArrangement()
      .filter(({ enabled }) => enabled)
      .map(({ arrangementId }) => arrangementId),
  );
  const lists = [...mixer.getChannelListGroups(), mixer.getChannels()];
  const unbound = new Set<Channel>();
  for (const list of lists) {
    for (const channel of list) {
      if (!extra.has(channel.getAssociation())) continue;
      if (!isNeutral(channel) || arrangementIds.has(channel.getName())) {
        throw new Error('Reopen audio to use the new Track’s mixer routing or controls.');
      }
      unbound.add(channel);
    }
  }
  if (!unbound.size) return false;
  for (const list of lists)
    list.splice(0, list.length, ...list.filter((channel) => !unbound.has(channel)));
  return true;
}
