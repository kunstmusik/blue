import type { Channel } from './channel';
import { mixerSubChannelAlias, type Mixer } from './mixer';
import { Send } from './send';

/** One authored Send. The destination is a saved bus name. */
export interface LiveRoutingSend {
  /** Stable Send identity within the proposal. */
  readonly id: string;
  /** Exact name of the destination return, or Master. */
  readonly destination: string;
  /** Finite linear gain in the inclusive range 0 through 1. */
  readonly amount: number;
  /** Whether the tap passes audio. Disabled taps are still graph edges. */
  readonly enabled: boolean;
  /** Position relative to the fader, when available in the document snapshot. */
  readonly tap?: 'pre' | 'post';
}

/** One mixer strip in the saved display order. */
export interface LiveRoutingStrip {
  /** Stable identity independent of the display name. */
  readonly id: string;
  /** Source strips have no addressable ingress name in the route graph. */
  readonly role: 'source' | 'return' | 'master';
  /** Saved display name, with its original whitespace. */
  readonly name: string;
  /** Exact output name. Omission uses the saved Master default. */
  readonly output?: string;
  /** Ordered Sends, with Pre entries followed by Post entries. */
  readonly sends: readonly LiveRoutingSend[];
}

/** A detached graph diagnostic suitable for comparing document transitions. */
export interface LiveRoutingIssue {
  /** Machine-readable description of the invalid proposal. */
  readonly code:
    | 'duplicate-id'
    | 'invalid-name'
    | 'duplicate-name'
    | 'invalid-destination'
    | 'invalid-send-amount'
    | 'cycle'
    | 'master-count';
  /** Affected strip identity, or an empty string for a missing Master. */
  readonly channelId: string;
  /** Affected Send identity when the issue pertains to a Send. */
  readonly entryId?: string;
  /** Saved destination associated with the issue, when applicable. */
  readonly destination?: string;
  /** Diagnostic for the project editor. */
  readonly message: string;
}

/** Detached routing plan with validated names resolved into stable strip identities. */
export interface LiveRoutingPlan {
  /** Original strip order with exact computed destinations. Master has no output ID. */
  readonly strips: readonly (Omit<LiveRoutingStrip, 'sends'> & {
    /** Resolved destination of the output, or null for Master. */
    readonly outputId: string | null;
    /** Authored Send taps in their original order with a resolved destination. */
    readonly sends: readonly (LiveRoutingSend & {
      /** Stable identity of the selected return or Master. */
      readonly targetId: string;
    })[];
  })[];
  /** Sources in display order, returns in reverse postorder, then Master. */
  readonly processingOrder: readonly string[];
}

interface Edge {
  readonly to: string;
  readonly label: string;
  readonly sendId?: string;
}

function outputName(label: string | undefined): string {
  return !label || label === 'master' ? 'Master' : label;
}

function analyzeRouting(graph: readonly LiveRoutingStrip[]) {
  const issues: LiveRoutingIssue[] = [];
  const masters = graph.filter(({ role }) => role === 'master');
  const master = masters[0];
  if (masters.length !== 1) {
    issues.push({
      code: 'master-count',
      channelId: master?.id ?? '',
      message: 'A mixer requires exactly one Master strip.',
    });
  }
  const targets = new Map<string, string>();
  const aliases = new Map<string, string>();
  const ids = new Set<string>();
  if (master) {
    targets.set('Master', master.id);
    aliases.set('Master', master.id);
  }

  for (const strip of graph) {
    if (!strip.id.trim() || ids.has(strip.id)) {
      issues.push({
        code: 'duplicate-id',
        channelId: strip.id,
        message: 'Mixer strips require unique identities.',
      });
    }
    ids.add(strip.id);
    if (strip.role !== 'return') continue;
    const alias = mixerSubChannelAlias(strip.name);
    if (!strip.name.trim() || strip.name === 'Master' || strip.name === 'master') {
      issues.push({
        code: 'invalid-name',
        channelId: strip.id,
        destination: strip.name,
        message: 'A subchannel needs a nonempty name distinct from Master.',
      });
      continue;
    }
    if (aliases.has(alias)) {
      issues.push({
        code: 'duplicate-name',
        channelId: strip.id,
        destination: strip.name,
        message: `The subchannel “${strip.name}” shares an audio destination with another strip.`,
      });
      continue;
    }
    targets.set(strip.name, strip.id);
    aliases.set(alias, strip.id);
  }

  const edges = new Map<string, Edge[]>();
  const sendIds = new Set<string>();
  for (const { id, role, output, sends } of graph) {
    const row: Edge[] = [];
    edges.set(id, row);
    const addEdge = (label: string, sendId?: string) => {
      const to = targets.get(label);
      if (to === undefined || role === 'master') {
        issues.push({
          code: 'invalid-destination',
          channelId: id,
          entryId: sendId,
          destination: label,
          message:
            role === 'master'
              ? 'Master cannot route to another mixer strip.'
              : `The mixer destination “${label}” does not exist.`,
        });
      } else {
        row.push({ to, label, sendId });
      }
    };
    if (role !== 'master' || outputName(output) !== 'Master') addEdge(outputName(output));
    for (const send of sends) {
      if (!send.id.trim() || sendIds.has(send.id)) {
        issues.push({
          code: 'duplicate-id',
          channelId: id,
          entryId: send.id,
          message: 'Mixer Sends require unique identities.',
        });
      }
      sendIds.add(send.id);
      if (!Number.isFinite(send.amount) || send.amount < 0 || send.amount > 1) {
        issues.push({
          code: 'invalid-send-amount',
          channelId: id,
          entryId: send.id,
          message: 'A Send amount must be between 0 and 1.',
        });
      }
      addEdge(outputName(send.destination), send.id);
    }
  }

  // Inspect every return edge, including disabled taps, so an edit that changes
  // which routes cause feedback can be distinguished from an unchanged legacy issue.
  const reaches = (start: string, goal: string): boolean => {
    const seen = new Set<string>();
    const pending = [start];
    while (pending.length) {
      const current = pending.pop()!;
      if (current === goal) return true;
      if (seen.has(current)) continue;
      seen.add(current);
      for (const { to } of edges.get(current) ?? []) pending.push(to);
    }
    return false;
  };
  for (const strip of graph) {
    if (strip.role !== 'return') continue;
    for (const { to, label, sendId } of edges.get(strip.id) ?? []) {
      if (reaches(to, strip.id)) {
        issues.push({
          code: 'cycle',
          channelId: strip.id,
          entryId: sendId,
          destination: label,
          message: `Routing “${strip.name}” to “${label}” would create a mixer cycle.`,
        });
      }
    }
  }

  return { issues, edges };
}

/**
 * Validates a full proposed mixer without changing the supplied snapshot.
 * @param graph - Strips in saved display order. Destinations are exact saved names.
 * @returns Diagnostics for ambiguous names, unresolved edges, invalid amounts or cycles.
 */
export function validateLiveRouting(
  graph: readonly LiveRoutingStrip[],
): readonly LiveRoutingIssue[] {
  return analyzeRouting(graph).issues;
}

/**
 * Resolves a valid authored mixer to detached identities and the stock mixer processing order.
 * @param graph - Authored strips in display order with each strip's Pre Sends before Post Sends.
 * @throws If any proposed route, name, identity or amount is invalid.
 */
export function buildLiveRoutingPlan(graph: readonly LiveRoutingStrip[]): LiveRoutingPlan {
  const { issues, edges } = analyzeRouting(graph);
  if (issues.length) throw new Error(issues[0]!.message);
  const returns = graph.filter(({ role }) => role === 'return');
  const returnIds = new Set(returns.map(({ id }) => id));
  const visited = new Set<string>();
  const returnOrder: string[] = [];
  const visit = (id: string) => {
    if (visited.has(id) || !returnIds.has(id)) return;
    visited.add(id);
    for (const { to } of edges.get(id)!) visit(to);
    returnOrder.push(id);
  };
  for (const { id } of returns) visit(id);
  const processingOrder = [
    ...graph.filter(({ role }) => role === 'source').map(({ id }) => id),
    ...returnOrder.reverse(),
    graph.find(({ role }) => role === 'master')!.id,
  ];
  return Object.freeze({
    strips: Object.freeze(
      graph.map((strip) => {
        const row = edges.get(strip.id)!;
        return Object.freeze({
          ...strip,
          outputId: strip.role === 'master' ? null : row[0]!.to,
          sends: Object.freeze(
            strip.sends.map((send, index) =>
              Object.freeze({ ...send, targetId: row[index + 1]!.to }),
            ),
          ),
        });
      }),
    ),
    processingOrder: Object.freeze(processingOrder),
  });
}

/**
 * Builds an isolated editor projection with the mixer model's current identities and values.
 * @param mixer - Authored mixer, including unvalidated legacy routes and disabled Sends.
 */
export function projectLiveRoutingMixer(mixer: Mixer): readonly LiveRoutingStrip[] {
  const makeStrip = (channel: Channel, role: LiveRoutingStrip['role']): LiveRoutingStrip => {
    const sends: LiveRoutingSend[] = [];
    for (const tap of ['pre', 'post'] as const) {
      const chain = tap === 'pre' ? channel.getPreEffects() : channel.getPostEffects();
      for (const entry of chain) {
        if (entry instanceof Send) {
          sends.push(
            Object.freeze({
              tap,
              id: entry.getRuntimeIdentity(),
              destination: entry.getSendChannel(),
              amount: entry.getLevel(),
              enabled: entry.isEnabled(),
            }),
          );
        }
      }
    }
    return Object.freeze({
      role,
      id: channel.getRuntimeIdentity(),
      name: channel.getName(),
      output: channel.getOutChannel(),
      sends: Object.freeze(sends),
    });
  };
  return Object.freeze([
    ...mixer.getAllSourceChannels().map((channel) => makeStrip(channel, 'source')),
    ...Array.from(mixer.getSubChannels(), (channel) => makeStrip(channel, 'return')),
    makeStrip(mixer.getMaster(), 'master'),
  ]);
}
