import {
  Send,
  type Mixer,
  validateLiveRouting,
  type Channel,
  type LiveRoutingIssue,
  type LiveRoutingSend,
  type LiveRoutingStrip,
} from '@blue/data';
import { getMixerChannelSnapshotId, getMixerEntrySnapshotId } from './project-editor/identity';
import type {
  MixerChainClipboardPayload,
  MixerSnapshot,
  MixerChannelSnapshot,
} from './project-editor';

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

export function mixerChannels(mixer: MixerSnapshot): MixerChannelSnapshot[] {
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
    [...validateLiveRouting(authoredGraph(before)), ...entryOwnershipIssues(before)],
    [...validateLiveRouting(authoredGraph(after)), ...entryOwnershipIssues(after)],
  )?.message;
}

function entryOwnershipIssues(mixer: Mixer): LiveRoutingIssue[] {
  const owners = new Set<string>();
  const issues: LiveRoutingIssue[] = [];
  for (const channel of [
    ...mixer.getAllSourceChannels(),
    ...mixer.getSubChannels(),
    mixer.getMaster(),
  ]) {
    for (const entry of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
      const entryId = getMixerEntrySnapshotId(entry);
      if (owners.has(entryId)) {
        issues.push({
          code: 'duplicate-id',
          channelId: getMixerChannelSnapshotId(channel),
          entryId,
          message: 'Mixer chain entries require unique owner identities.',
        });
      }
      owners.add(entryId);
    }
  }
  return issues;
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
  if (!source || source.role === 'master') return invalidSource(channelId);
  if (entryId !== undefined && !source.sends.some((send) => send.id === entryId)) {
    return invalidSource(channelId, 'The Send is no longer available.', entryId);
  }
  // Preserve the current output's legacy diagnostic if it is still invalid.
  const existingOutput =
    kind === 'output' && source.output === target
      ? before.find((issue) => issue.channelId === channelId && issue.entryId === undefined)
      : undefined;
  if (existingOutput) return displayIssue(existingOutput, graph, false);
  const [id] = proposalSendIds(graph, 1);
  const add = { id: id!, destination: target, amount: 0, enabled: false };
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

function invalidSource(
  channelId: string,
  message = 'The source channel is unavailable',
  entryId?: string,
): MixerRoutingIssue {
  return { code: 'invalid-route', severity: 'error', channelId, entryId, message };
}

function proposalSendIds(graph: readonly LiveRoutingStrip[], count: number): string[] {
  const used = new Set(graph.flatMap((strip) => strip.sends.map(({ id }) => id)));
  const ids: string[] = [];
  let ordinal = 0;
  while (ids.length < count) {
    const id = `proposed-send:${ordinal++}`;
    if (!used.has(id)) ids.push(id);
  }
  return ids;
}

function proposalIssue(
  before: readonly LiveRoutingStrip[],
  after: readonly LiveRoutingStrip[],
): MixerRoutingIssue | null {
  const issue = firstNewIssue(validateLiveRouting(before), validateLiveRouting(after));
  return issue ? displayIssue(issue, after, false) : null;
}

export function validateChainEntryMove(
  mixer: MixerSnapshot,
  fromChannelId: string,
  entryId: string,
  toChannelId: string,
): MixerRoutingIssue | null {
  const channels = mixerChannels(mixer);
  const source = channels.find(({ id }) => id === fromChannelId);
  const entry =
    source && [...source.preChain, ...source.postChain].find((item) => item.entryId === entryId);
  if (!entry)
    return invalidSource(fromChannelId, 'The mixer chain entry is no longer available.', entryId);
  if (!channels.some(({ id }) => id === toChannelId)) return invalidSource(toChannelId);
  if (entry.kind !== 'send' || fromChannelId === toChannelId) return null;

  const graph = snapshotGraph(mixer);
  const send = graph
    .find(({ id }) => id === fromChannelId)!
    .sends.find(({ id }) => id === entryId)!;
  const after = graph.map((strip) =>
    strip.id === fromChannelId
      ? { ...strip, sends: strip.sends.filter(({ id }) => id !== entryId) }
      : strip.id === toChannelId
        ? { ...strip, sends: [...strip.sends, send] }
        : strip,
  );
  return proposalIssue(graph, after);
}

export function validateChainEntryPaste(
  mixer: MixerSnapshot,
  channelId: string,
  payload: MixerChainClipboardPayload,
): MixerRoutingIssue | null {
  const graph = snapshotGraph(mixer);
  if (!graph.some(({ id }) => id === channelId)) return invalidSource(channelId);

  const sends = payload.entries.filter((entry) => entry.kind === 'send');
  const ids = proposalSendIds(graph, sends.length);
  const additions: LiveRoutingSend[] = [];
  for (const [index, entry] of sends.entries()) {
    let destination = entry.sendChannel;
    if (entry.targetChannelId !== undefined) {
      const target = graph.find(
        (strip) => strip.role !== 'source' && strip.id === entry.targetChannelId,
      );
      if (!target)
        return {
          code: 'missing-target',
          severity: 'error',
          channelId,
          entryId: entry.entryId,
          targetName: destination,
          message: `The copied Send destination “${destination}” is no longer available.`,
        };
      destination = target.name;
    }
    additions.push({ id: ids[index]!, destination, amount: entry.level, enabled: entry.enabled });
  }
  return proposalIssue(
    graph,
    graph.map((strip) =>
      strip.id === channelId ? { ...strip, sends: [...strip.sends, ...additions] } : strip,
    ),
  );
}

export function validateSubChannelRename(
  mixer: MixerSnapshot,
  channelId: string,
  name: string,
): MixerRoutingIssue | null {
  const graph = snapshotGraph(mixer);
  const source = graph.find((strip) => strip.id === channelId && strip.role === 'return');
  if (!source) return invalidSource(channelId);
  if (source.name === name) return null;

  return proposalIssue(
    graph,
    graph.map((strip) => ({
      ...strip,
      name: strip.id === channelId ? name : strip.name,
      output: strip.output === source.name ? name : strip.output,
      sends: strip.sends.map((send) =>
        send.destination === source.name ? { ...send, destination: name } : send,
      ),
    })),
  );
}

export interface MixerTargetChoice {
  target: MixerChannelSnapshot;
  issue: MixerRoutingIssue | null;
}

function targetChoices(
  mixer: MixerSnapshot,
  channelId: string,
  kind: 'output' | 'send',
  entryId?: string,
): MixerTargetChoice[] {
  const graph = snapshotGraph(mixer);
  const before = validateLiveRouting(graph);
  return [...mixer.subChannels, mixer.master].map((target) => ({
    target,
    issue: validateTarget(graph, before, channelId, target.name, kind, entryId),
  }));
}

export function getOutputTargetChoices(
  mixer: MixerSnapshot,
  channelId: string,
): MixerTargetChoice[] {
  return targetChoices(mixer, channelId, 'output');
}

export function getSendTargetChoices(
  mixer: MixerSnapshot,
  channelId: string,
  entryId?: string,
): MixerTargetChoice[] {
  return targetChoices(mixer, channelId, 'send', entryId);
}

export function getValidOutputTargets(
  mixer: MixerSnapshot,
  channelId: string,
): MixerChannelSnapshot[] {
  return getOutputTargetChoices(mixer, channelId).flatMap(({ target, issue }) =>
    issue ? [] : [target],
  );
}

export function getValidSendTargets(
  mixer: MixerSnapshot,
  channelId: string,
  entryId?: string,
): MixerChannelSnapshot[] {
  return getSendTargetChoices(mixer, channelId, entryId).flatMap(({ target, issue }) =>
    issue ? [] : [target],
  );
}
