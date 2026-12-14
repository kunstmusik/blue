import type { Channel } from '../mixer/channel';
import {
  liveMixerEffectCapacity,
  type LiveMixerRoutingManifest,
  type LiveMixerPlan,
  type LiveMixerRouteSend,
} from '../mixer/live-mixer-plan';
import { buildLiveRoutingPlan, projectLiveRoutingMixer } from '../mixer/live-routing-plan';
import { type Mixer, mixerSubChannelAlias } from '../mixer/mixer';
import type { BlueMixerGateContext } from './csd-mixer-codegen';

const stripRoles = { source: 0, return: 1, master: 2 } as const;

/** Route v1's scratch storage, shared with MixerRevisionPublication::bindRouteAudio.
 * Check the installed slots before emitting host opcodes. The fixed mixer
 * remains available when the optional scratch pool is too small. */
export function fitsRoutingScratch(strips: number, channels: number, ksmps: number): boolean {
  const samples = (128 * 1024 * 1024) / Float64Array.BYTES_PER_ELEMENT;
  return (
    [strips, channels, ksmps].every((n) => Number.isSafeInteger(n) && n > 0) &&
    strips <= Math.floor(samples / channels / ksmps)
  );
}

export function buildLiveRoutingManifest(
  mixer: Mixer,
  plan: LiveMixerPlan,
  context: BlueMixerGateContext,
  channelIds: ReadonlyMap<Channel, number>,
): LiveMixerRoutingManifest | undefined {
  const authored = projectLiveRoutingMixer(mixer);
  let graph;
  try {
    graph = buildLiveRoutingPlan(authored);
  } catch {
    // Keep the established playback path for an invalid legacy topology.
    return undefined;
  }
  const channels = [...mixer.getAllSourceChannels(), ...mixer.getSubChannels(), mixer.getMaster()];
  const slots = new Map(
    channels.map(
      (channel) => [channel.getRuntimeIdentity(), plan.sites.get(channel)! / 2] as const,
    ),
  );
  const ordinals = { source: 0, return: 0, master: 0 };
  if (
    channels.some((channel) => {
      const level = channel.getLevel();
      const supportedLevel =
        level === -Infinity ||
        (Number.isFinite(level) && level < 20 * Math.log10(Number.MAX_VALUE));
      return !supportedLevel || !(channel.getPan() >= 0 && channel.getPan() <= 1);
    })
  )
    return undefined;
  const sendCount = graph.strips.reduce((count, strip) => count + strip.sends.length, 0);
  if (sendCount > liveMixerEffectCapacity) return undefined;
  const usedTokens = new Set(plan.sends.values());
  let nextToken = liveMixerEffectCapacity;
  const reserveToken = () => {
    while (usedTokens.has(nextToken)) nextToken++;
    return nextToken++;
  };
  const sends: LiveMixerRouteSend[] = [];
  const strips = graph.strips.map(({ id, role, name, outputId, sends: destinations }, index) => {
    const channel = channels[index]!;
    const byId = new Map(destinations.map((send) => [send.id, send.targetId]));
    for (const send of [
      ...channel.getPreEffects().getSends(),
      ...channel.getPostEffects().getSends(),
    ]) {
      const token = plan.sends.get(send) ?? reserveToken();
      const amountChannel = send.getLevelParameter().getCompilationVarName();
      sends.push({
        id: send.getRuntimeIdentity(),
        token,
        destination: slots.get(byId.get(send.getRuntimeIdentity())!)!,
        enabled: send.isEnabled(),
        amount: send.getLevel(),
        gate: context.state.gates[context.sendGateOrdinals.get(send)!] ?? 0,
        ...(amountChannel && { amountChannel }),
      });
    }
    const outputGate = context.outputGateOrdinals.get(context.channelOrdinals.get(channel)!)!;
    return {
      id,
      role,
      name,
      slot: slots.get(id)!,
      output: outputId === null ? null : slots.get(outputId)!,
      ordinal: ordinals[role]++,
      levelDb: channel.getLevel(),
      pan: channel.getPan(),
      gate: context.state.gates[outputGate] ?? 1,
      meterKey:
        role === 'source'
          ? String(channelIds.get(channel))
          : role === 'master'
            ? 'sub_Master'
            : `route_${slots.get(id)!}_1`,
    };
  });
  const dependencies = new Set(mixer.getSubChannelDependencies());
  return Object.freeze({
    version: 1,
    namedIngress: Object.freeze(
      strips
        .filter(
          ({ role, name }) => role === 'master' || (role === 'return' && dependencies.has(name)),
        )
        .map(({ id }) => id),
    ),
    strips: Object.freeze(strips.map((strip) => Object.freeze(strip))),
    sends: Object.freeze(sends.map((send) => Object.freeze(send))),
  });
}

/** Capture exact referenced startup buses after arrangement and widget expansion. */
export function includeCompiledRoutingIngress(
  manifest: LiveMixerRoutingManifest,
  orchestra: string,
  namedDestinations: readonly string[],
): LiveMixerRoutingManifest {
  const already = new Set(manifest.namedIngress);
  const names = new Set(namedDestinations);
  const aliases = new Set(
    Array.from(orchestra.matchAll(/\bga_bluesub_([A-Za-z0-9_]+)_\d+\b/g), (match) => match[1]!),
  );
  const declared = new Set<string>();
  for (const { role, name, id } of manifest.strips) {
    if (role === 'source') continue;
    const alias = mixerSubChannelAlias(name);
    declared.add(alias);
    if (names.has(name) || aliases.has(alias)) already.add(id);
  }
  const unmappedIngress = [...aliases]
    .filter((alias) => !declared.has(alias))
    .map((alias) => `ga_bluesub_${alias}_0`);
  return Object.freeze({
    ...manifest,
    namedIngress: Object.freeze([...already]),
    ...(unmappedIngress.length && { unmappedIngress: Object.freeze(unmappedIngress) }),
  });
}

export function liveRoutingStartupMarkers(
  manifest: LiveMixerRoutingManifest,
  width: number,
): string {
  return [
    `;@blue-live-mixer-routing-v1 ${width}`,
    ...manifest.strips.map(
      ({ slot, role, output, levelDb, pan, gate }) =>
        `;@blue-live-mixer-route-strip ${slot} ${stripRoles[role]} ${output ?? 65535} 1 ${levelDb} ${pan} ${gate}`,
    ),
    ...manifest.sends.map(
      ({ token, destination, enabled, amount, gate }) =>
        `;@blue-live-mixer-route-send ${token} ${destination} 1 ${Number(enabled)} ${amount} ${gate}`,
    ),
  ].join('\n');
}

export function emitRoutingInput(slot: number, inputs: readonly string[], lines: string[]): void {
  for (const [lane, signal] of inputs.entries()) {
    lines.push(`blueMixerRouteSeed ${slot}, ${lane}, ${signal}`);
  }
}

export function emitRoutingOutput(signals: readonly string[], lines: string[]): void {
  lines.push('kMixRouteDestination blueMixerRouteOutput kMixRouteSlot');
  for (const [lane, signal] of signals.entries()) {
    lines.push(`blueMixerRouteAdd kMixRouteDestination, ${lane}, ${signal}`);
  }
}

/** Apply changed committed values only. The unchanged compiled channels remain
 * authoritative for previews and block-clock automation. */
export function emitRoutingStripControlBindings(
  channel: Channel,
  slot: number,
  lines: string[],
): void {
  const level = channel.getLevelParameter().getCompilationVarName();
  const pan = channel.getPanParameter().getCompilationVarName();
  if (!level && !pan) return;
  lines.push(
    `kMixCommittedRole, kMixCommittedLevel, kMixCommittedPan, kMixCommittedGate blueMixerRouteControls ${slot}`,
  );
  if (level) {
    const initial = channel.getLevel() === -Infinity ? -10000 : channel.getLevel();
    lines.push(
      `kMixPriorLevel${slot} init ${initial}`,
      'kMixCommittedLevel = max(kMixCommittedLevel, -10000)',
      `if kMixCommittedLevel != kMixPriorLevel${slot} then`,
      `  ${level} = kMixCommittedLevel`,
      `  kMixPriorLevel${slot} = kMixCommittedLevel`,
      'endif',
    );
  }
  if (pan) {
    lines.push(
      `kMixPriorPan${slot} init ${channel.getPan()}`,
      `if kMixCommittedPan != kMixPriorPan${slot} then`,
      `  ${pan} = kMixCommittedPan`,
      `  kMixPriorPan${slot} = kMixCommittedPan`,
      'endif',
    );
  }
}

/** One table entry keeps the same compiled controls however the Send is routed. */
export function emitRoutingSendBindings(
  manifest: LiveMixerRoutingManifest,
  lines: string[],
  gate: (id: string) => string | undefined,
  gateStep: string,
): void {
  if (!manifest.sends.length) return;
  const bindings = Array.from({ length: liveMixerEffectCapacity }, () => 0);
  for (const { token } of manifest.sends) bindings[token - liveMixerEffectCapacity] = 1;
  lines.push(
    `kMixStartupSendBound[] fillarray ${bindings.join(', ')}`,
    `kMixStartupSendGain[] init ${liveMixerEffectCapacity}`,
  );
  for (const { token, id, amount, amountChannel } of manifest.sends) {
    const index = token - liveMixerEffectCapacity;
    let state = gate(id);
    lines.push(
      `kMixCommittedSendTarget, kMixCommittedSendAmount, kMixCommittedSendGate blueMixerRouteSend ${token}`,
    );
    if (amountChannel) {
      lines.push(
        `kMixPriorSendAmount${index} init ${amount}`,
        `if kMixCommittedSendTarget >= 0 && kMixCommittedSendAmount != kMixPriorSendAmount${index} then`,
        `  ${amountChannel} = kMixCommittedSendAmount`,
        `  kMixPriorSendAmount${index} = kMixCommittedSendAmount`,
        'endif',
      );
    }
    if (state === undefined) {
      // Disabled startup Sends keep their compiled controls for later reactivation.
      state = `kMixDisabledSendGate${index}`;
      lines.push(`${state} init 0`);
      lines.push(`${state} += limit(kMixCommittedSendGate - ${state}, -${gateStep}, ${gateStep})`);
    }
    lines.push(
      `kMixStartupSendGain[${index}] = ${amountChannel ?? 'kMixCommittedSendAmount'} * ${state}`,
    );
  }
}

export function emitRoutingSend(
  hasStartupBindings: boolean,
  signals: readonly string[],
  lines: string[],
): void {
  lines.push('kMixRouteTarget, kMixRouteAmount, kMixRouteSendGate blueMixerRouteSend kMixEntry');
  lines.push('if kMixRouteTarget >= 0 then');
  lines.push('kMixSendGain = kMixRouteAmount * kMixRouteSendGate');
  if (hasStartupBindings) {
    lines.push(`kMixStartupSendIndex = kMixEntry - ${liveMixerEffectCapacity}`);
    lines.push('if kMixStartupSendBound[kMixStartupSendIndex] == 1 then');
    lines.push('kMixSendGain = kMixStartupSendGain[kMixStartupSendIndex]', 'endif');
  }
  for (const [lane, signal] of signals.entries()) {
    lines.push(`blueMixerRouteAdd kMixRouteTarget, ${lane}, ${signal} * kMixSendGain`);
  }
  lines.push('endif');
}
