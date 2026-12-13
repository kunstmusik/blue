import {
  Send,
  type Mixer,
  validateLiveRouting,
  type Channel,
  type LiveRoutingIssue,
  type LiveRoutingStrip,
} from '@blue/data';
import { getMixerChannelSnapshotId, getMixerEntrySnapshotId } from './project-editor/identity';
import type { MixerSnapshot, MixerChannelSnapshot } from './project-editor';

export interface MixerRoutingValidationResult {
  issues: MixerRoutingIssue[];
}

export interface MixerRoutingIssue {
  severity: 'warning' | 'error';
  code:
    | 'self-output'
    | 'self-send'
    | 'feedback-risk'
    | 'missing-target'
    | 'invalid-paste-target'
    | 'invalid-route';
  channelId: string;
  entryId?: string;
  targetName?: string;
  message: string;
}

function mixerChannels(mixer: MixerSnapshot): MixerChannelSnapshot[] {
  return [
    ...mixer.channelListGroups.flatMap((group) => group.channels),
    ...mixer.channels,
    ...mixer.subChannels,
    mixer.master,
  ];
}

function snapshotGraph(mixer: MixerSnapshot): LiveRoutingStrip[] {
  return mixerChannels(mixer).map((channel) => ({
    id: channel.id,
    role:
      channel.channelKind === 'master'
        ? 'master'
        : channel.channelKind === 'subChannel'
          ? 'return'
          : 'source',
    name: channel.name,
    output: channel.outChannel,
    sends: [...channel.preChain, ...channel.postChain].flatMap((entry) =>
      entry.kind === 'send'
        ? [
            {
              id: entry.entryId,
              destination: entry.sendChannel,
              amount: entry.level,
              enabled: entry.enabled,
            },
          ]
        : [],
    ),
  }));
}

function authoredGraph(mixer: Mixer): LiveRoutingStrip[] {
  const strip = (channel: Channel, role: LiveRoutingStrip['role']): LiveRoutingStrip => ({
    id: getMixerChannelSnapshotId(channel),
    role,
    name: channel.getName(),
    output: channel.getOutChannel(),
    sends: [...channel.getPreEffects(), ...channel.getPostEffects()].flatMap((entry) =>
      entry instanceof Send
        ? [
            {
              id: getMixerEntrySnapshotId(entry),
              destination: entry.getSendChannel(),
              amount: entry.getLevel(),
              enabled: entry.isEnabled(),
            },
          ]
        : [],
    ),
  });
  return [
    ...mixer.getAllSourceChannels().map((channel) => strip(channel, 'source')),
    ...mixer.getSubChannels().map((channel) => strip(channel, 'return')),
    strip(mixer.getMaster(), 'master'),
  ];
}

function firstNewIssue(
  before: readonly LiveRoutingIssue[],
  after: readonly LiveRoutingIssue[],
): LiveRoutingIssue | undefined {
  const key = (issue: LiveRoutingIssue) =>
    JSON.stringify([issue.code, issue.channelId, issue.entryId, issue.destination, issue.message]);
  const baseline = new Set(before.map(key));
  return after.find((issue) => !baseline.has(key(issue)));
}

/** Keep unrelated legacy defects intact and accept corrective edits. */
export function validateAuthoredMixerChange(before: Mixer, after: Mixer): string | undefined {
  return firstNewIssue(
    validateLiveRouting(authoredGraph(before)),
    validateLiveRouting(authoredGraph(after)),
  )?.message;
}

function displayIssue(
  issue: LiveRoutingIssue,
  channels: readonly LiveRoutingStrip[],
  existing: boolean,
): MixerRoutingIssue {
  const source = channels.find((channel) => channel.id === issue.channelId);
  let code: MixerRoutingIssue['code'] = 'invalid-route';
  let message = issue.message;
  if (issue.code === 'cycle') {
    code = 'feedback-risk';
  }
  if (issue.code === 'invalid-destination' || issue.code === 'cycle') {
    if (source?.name === issue.destination && source?.role !== 'master') {
      code = issue.entryId === undefined ? 'self-output' : 'self-send';
    } else if (issue.code === 'invalid-destination') {
      if (
        channels.some((channel) => channel.role === 'source' && channel.name === issue.destination)
      ) {
        code = 'invalid-paste-target';
        message = issue.entryId
          ? 'Cannot send to an instrument channel'
          : 'Cannot output to an instrument channel';
      } else {
        code = 'missing-target';
      }
    }
  }
  return {
    code,
    message,
    severity: existing && code === 'feedback-risk' ? 'warning' : 'error',
    channelId: issue.channelId,
    entryId: issue.entryId,
    targetName: issue.destination,
  };
}

export function validateMixerRouting(mixer: MixerSnapshot): MixerRoutingValidationResult {
  const graph = snapshotGraph(mixer);
  return { issues: validateLiveRouting(graph).map((issue) => displayIssue(issue, graph, true)) };
}

function validateTarget(
  graph: readonly LiveRoutingStrip[],
  before: readonly LiveRoutingIssue[],
  channelId: string,
  target: string,
  kind: 'output' | 'send',
  entryId?: string,
): MixerRoutingIssue | null {
  const source = graph.find((strip) => strip.id === channelId);
  if (!source || source.role === 'master') {
    return {
      code: 'invalid-route',
      channelId,
      message: 'The source channel is unavailable',
      severity: 'error',
    };
  }
  // Preserve the current output's legacy diagnostic if it is still invalid.
  const existingOutput =
    kind === 'output' && source.output === target
      ? before.find((issue) => issue.channelId === channelId && issue.entryId === undefined)
      : undefined;
  if (existingOutput) return displayIssue(existingOutput, graph, false);
  const add = { id: 'proposed-send', destination: target, amount: 0, enabled: false };
  while (graph.some((strip) => strip.sends.some((send) => send.id === add.id))) add.id += ':';
  const updated =
    kind === 'output'
      ? { ...source, output: target }
      : {
          ...source,
          sends: entryId
            ? source.sends.map((send) =>
                send.id === entryId ? { ...send, destination: target } : send,
              )
            : [...source.sends, add],
        };
  // A label is resolved as a label, even when it has the shape of an editor ID.
  const after = graph.map((strip) => (strip === source ? updated : strip));
  const issue = firstNewIssue(before, validateLiveRouting(after));
  return issue ? displayIssue(issue, graph, false) : null;
}

export function validateSendTarget(
  mixer: MixerSnapshot,
  sourceChannelId: string,
  targetName: string,
  entryId?: string,
): MixerRoutingIssue | null {
  const graph = snapshotGraph(mixer);
  return validateTarget(
    graph,
    validateLiveRouting(graph),
    sourceChannelId,
    targetName,
    'send',
    entryId,
  );
}

export function validateOutputTarget(
  mixer: MixerSnapshot,
  channelId: string,
  targetName: string,
): MixerRoutingIssue | null {
  const graph = snapshotGraph(mixer);
  return validateTarget(graph, validateLiveRouting(graph), channelId, targetName, 'output');
}

function validTargets(
  mixer: MixerSnapshot,
  channelId: string,
  kind: 'output' | 'send',
  entryId?: string,
): MixerChannelSnapshot[] {
  const graph = snapshotGraph(mixer);
  const before = validateLiveRouting(graph);
  return [...mixer.subChannels, mixer.master].filter(
    (candidate) => !validateTarget(graph, before, channelId, candidate.name, kind, entryId),
  );
}

export function getValidOutputTargets(
  mixer: MixerSnapshot,
  channelId: string,
): MixerChannelSnapshot[] {
  return validTargets(mixer, channelId, 'output');
}

export function getValidSendTargets(
  mixer: MixerSnapshot,
  channelId: string,
  entryId?: string,
): MixerChannelSnapshot[] {
  return validTargets(mixer, channelId, 'send', entryId);
}
