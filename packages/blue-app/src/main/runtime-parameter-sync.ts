import {
  BSBGroup,
  BSBHSliderBank,
  BSBVSliderBank,
  BSBWidget,
  BSBXYController,
  BlueSynthBuilder,
  Channel,
  Effect,
  Send,
  TrackLayerGroup,
  getArrangementOwnerParameters,
  getMixerOwnerParameters,
  getProjectParameterCatalog,
  getTrackOwnerParameters,
} from '@blue/data';
import type {
  Arrangement,
  BlueData,
  CompiledBlueX7Binding,
  CompiledPannerBindings,
  EffectsChain,
  Mixer,
  LiveMixerManifest,
  Parameter,
  Score,
} from '@blue/data';
import {
  getKnownMixerChannelSnapshotId,
  getMixerChannelSnapshotId,
  getKnownMixerEntrySnapshotId,
} from '../shared/project-editor/identity';
import type { RuntimeBinding } from './project-runtime-reconciliation';

export interface RuntimeParameterSyncResult {
  liveCount: number;
  compiledCount: number;
}

export function syncCompiledRuntimeParameterNames(
  arrangement: Arrangement,
  mixer: Mixer,
  compiledParameters?: Parameter[],
  score?: Score,
  liveMixer?: LiveMixerManifest,
): RuntimeParameterSyncResult {
  const liveParameters = [
    ...getArrangementOwnerParameters(arrangement).map((entry) => entry.parameter),
    ...(score ? getTrackOwnerParameters(score).map((entry) => entry.parameter) : []),
    // Pan joins the live enumeration only when the compile included it
    // (mixer panning enabled); otherwise positional name syncing would
    // misalign every mixer parameter after the first channel's volume.
    ...getMixerOwnerParameters(mixer, mixer.isPanningEnabled()),
  ];

  for (const parameter of liveParameters) {
    parameter.setCompilationVarName('');
  }

  const compiledCount = compiledParameters?.length ?? 0;
  if (!compiledParameters || compiledParameters.length === 0) {
    return {
      liveCount: liveParameters.length,
      compiledCount,
    };
  }

  // Attempt stable match by parameter uniqueId first
  const compiledById = new Map<string, string>();
  for (const cp of compiledParameters) {
    const varName = cp.getCompilationVarName();
    if (varName) {
      compiledById.set(cp.getUniqueId(), varName);
    }
  }

  const ownedEffectParameters = new Set<Parameter>();
  if (liveMixer) {
    const effectBindings = new Map(
      liveMixer.sites.flatMap(({ entries }) =>
        entries.flatMap((entry) =>
          entry.kind === 'effect' && entry.slot !== null
            ? [
                [
                  entry.id,
                  new Map(entry.numericBindings.map(({ id, channel }) => [id, channel])),
                ] as const,
              ]
            : [],
        ),
      ),
    );
    const channels = [
      ...mixer.getAllSourceChannels(),
      ...mixer.getSubChannels(),
      mixer.getMaster(),
    ];
    for (const channel of channels) {
      for (const effect of [...channel.getPreEffects(), ...channel.getPostEffects()]) {
        if (!(effect instanceof Effect)) continue;
        const bindings = effectBindings.get(
          getKnownMixerEntrySnapshotId(effect) ?? effect.getRuntimeIdentity(),
        );
        for (const parameter of effect.getParameters()) {
          ownedEffectParameters.add(parameter);
          const name = bindings?.get(parameter.getUniqueId());
          if (name) parameter.setCompilationVarName(name);
        }
      }
    }
  }

  let matchedAny = false;
  for (const lp of liveParameters) {
    if (ownedEffectParameters.has(lp)) continue;
    const varName = compiledById.get(lp.getUniqueId());
    if (varName) {
      lp.setCompilationVarName(varName);
      matchedAny = true;
    }
  }

  // Fall back to positional copying if unique IDs did not match (e.g. synthetic test fixtures)
  if (!matchedAny && !liveMixer) {
    const count = Math.min(liveParameters.length, compiledParameters.length);
    for (let index = 0; index < count; index += 1) {
      liveParameters[index]!.setCompilationVarName(
        compiledParameters[index]!.getCompilationVarName() ?? '',
      );
    }
  }

  return {
    liveCount: liveParameters.length,
    compiledCount,
  };
}

/**
 * Builds a generation-scoped RuntimeBindingRegistry mapping owner/parameter
 * keys (`${ownerKey}::${parameterId}`) to compiled channel names or automation
 * capabilities. Replaces legacy positional copying and global singletons.
 */
export function buildRuntimeBindingRegistry(
  data: BlueData,
  compiledParameters?: readonly Parameter[],
  blueX7Bindings?: readonly CompiledBlueX7Binding[],
  pannerBindings?: CompiledPannerBindings,
): Map<string, RuntimeBinding> {
  const registry = new Map<string, RuntimeBinding>();

  const compiledById = new Map<string, string>();
  const compiledByName = new Map<string, string>();
  for (const cp of compiledParameters ?? []) {
    const varName = cp.getCompilationVarName();
    if (varName) {
      compiledById.set(cp.getUniqueId(), varName);
      if (cp.getName()) {
        compiledByName.set(cp.getName(), varName);
      }
    }
  }

  const resolveVarName = (param: Parameter): string | undefined => {
    return (
      compiledById.get(param.getUniqueId()) ||
      param.getCompilationVarName() ||
      compiledByName.get(param.getName()) ||
      undefined
    );
  };

  const registerBsbWidgetAliases = (
    ownerKeys: readonly string[],
    owner: BlueSynthBuilder | Effect,
  ): void => {
    const visit = (widget: BSBWidget): void => {
      if (widget instanceof BSBGroup) {
        for (const child of widget.getChildren()) visit(child);
        return;
      }
      if (!widget.objectName || !widget.id) return;

      const aliases: Array<[string, string]> = [[`bsb:${widget.id}`, widget.objectName]];
      if (widget instanceof BSBXYController) {
        aliases.push(
          [`bsb:${widget.id}:xValue`, `${widget.objectName}X`],
          [`bsb:${widget.id}:yValue`, `${widget.objectName}Y`],
        );
      } else if (widget instanceof BSBHSliderBank || widget instanceof BSBVSliderBank) {
        for (let index = 0; index < widget.sliders.length; index += 1) {
          aliases.push([`bsb:${widget.id}[${index}]`, `${widget.objectName}_${index}`]);
        }
      } else {
        aliases.push(
          [`bsb:${widget.id}:selected`, widget.objectName],
          [`bsb:${widget.id}:selectedIndex`, widget.objectName],
        );
      }

      for (const ownerKey of ownerKeys) {
        for (const [alias, parameterName] of aliases) {
          const binding = registry.get(`${ownerKey}::bsb:${parameterName}`);
          if (binding) registry.set(`${ownerKey}::${alias}`, binding);
        }
      }
    };

    visit(owner.getGraphicInterface().getRootGroup());
  };

  // A freshly authored mixer control has no binding in an older CSD.
  // Channel/Send parameter names repeat and cannot prove ownership.
  const resolveMixerVarName = (parameter: Parameter) =>
    compiledById.get(parameter.getUniqueId()) || parameter.getCompilationVarName() || undefined;

  // 1. Mixer Channels, Sends, Effects
  const mixer = data.getMixer();
  if (mixer.isEnabled()) {
    const registerChannel = (channel: Channel, channelId: string) => {
      const levelParam = channel.getLevelParameter();
      const levelVar = resolveMixerVarName(levelParam);
      if (levelVar) {
        registry.set(`${channelId}::level`, { kind: 'channel', channel: levelVar });
        registry.set(`${channelId}::volume`, { kind: 'channel', channel: levelVar });
      }
      const panVar = resolveMixerVarName(channel.getPanParameter());
      if (panVar) {
        registry.set(`${channelId}::pan`, { kind: 'channel', channel: panVar });
      }
      const panWidthVar = resolveMixerVarName(channel.getPanWidthParameter());
      if (panWidthVar) {
        registry.set(`${channelId}::panWidth`, { kind: 'channel', channel: panWidthVar });
      }
      const dualPanLeftVar = resolveMixerVarName(channel.getDualPanLeftParameter());
      if (dualPanLeftVar) {
        registry.set(`${channelId}::dualPanLeft`, { kind: 'channel', channel: dualPanLeftVar });
      }
      const dualPanRightVar = resolveMixerVarName(channel.getDualPanRightParameter());
      if (dualPanRightVar) {
        registry.set(`${channelId}::dualPanRight`, { kind: 'channel', channel: dualPanRightVar });
      }

      const registerChain = (chain: EffectsChain) => {
        for (const entry of chain) {
          const entrySnapshotId = getKnownMixerEntrySnapshotId(entry);
          const entryUniqueId =
            typeof (entry as unknown as { getUniqueId?: unknown }).getUniqueId === 'function'
              ? (entry as unknown as { getUniqueId: () => string }).getUniqueId()
              : undefined;

          if (entry instanceof Send) {
            const sendLevelParam = entry.getLevelParameter();
            const sendVar = resolveMixerVarName(sendLevelParam);
            if (sendVar) {
              if (entrySnapshotId) {
                registry.set(`${channelId}:${entrySnapshotId}::sendLevel`, {
                  kind: 'channel',
                  channel: sendVar,
                });
              }
              if (entryUniqueId && entryUniqueId !== entrySnapshotId) {
                registry.set(`${channelId}:${entryUniqueId}::sendLevel`, {
                  kind: 'channel',
                  channel: sendVar,
                });
              }
            }
          } else if (entry instanceof Effect) {
            for (const param of entry.getParameters()) {
              const pVar = resolveVarName(param);
              if (pVar) {
                if (entrySnapshotId) {
                  const binding = { kind: 'channel' as const, channel: pVar };
                  registry.set(`${channelId}:${entrySnapshotId}::bsb:${param.getName()}`, binding);
                  registry.set(`effect:${entrySnapshotId}::bsb:${param.getName()}`, binding);
                }
                if (entryUniqueId && entryUniqueId !== entrySnapshotId) {
                  registry.set(`${channelId}:${entryUniqueId}::bsb:${param.getName()}`, {
                    kind: 'channel',
                    channel: pVar,
                  });
                }
              }
            }
            const ownerKeys = entrySnapshotId
              ? [`${channelId}:${entrySnapshotId}`, `effect:${entrySnapshotId}`]
              : [];
            if (entryUniqueId && entryUniqueId !== entrySnapshotId) {
              ownerKeys.push(`${channelId}:${entryUniqueId}`);
            }
            registerBsbWidgetAliases(ownerKeys, entry);
          }
        }
      };

      registerChain(channel.getPreEffects());
      registerChain(channel.getPostEffects());
    };

    const channels = [
      mixer.getMaster(),
      ...mixer.getAllSourceChannels(),
      ...mixer.getSubChannels(),
    ];
    const canonicalIds = new Set<string>();
    for (const channel of channels) {
      const id = getMixerChannelSnapshotId(channel);
      canonicalIds.add(id);
      registerChannel(channel, id);
    }

    // Some older callers use a name or a previous snapshot ID. Only retain
    // aliases that still identify one owner and cannot overwrite canonical IDs.
    const aliases = new Map<string, Channel | null>();
    for (const channel of channels) {
      for (const alias of [channel.getName(), getKnownMixerChannelSnapshotId(channel)]) {
        if (!alias || canonicalIds.has(alias)) continue;
        const previous = aliases.get(alias);
        aliases.set(alias, previous === undefined || previous === channel ? channel : null);
      }
    }
    for (const [alias, channel] of aliases) {
      if (channel) registerChannel(channel, alias);
    }
  }

  // 2. Arrangement Instruments (BSB)
  const arrangement = data.getArrangement();
  for (const ia of arrangement.getArrangement()) {
    if (!ia.enabled || !ia.instr) continue;
    const assignmentId = ia.arrangementId;
    if (ia.instr instanceof BlueSynthBuilder) {
      const ownerKeys = [assignmentId, `arrangement:${assignmentId}`];
      for (const param of ia.instr.getParameters()) {
        const pVar = resolveVarName(param);
        if (pVar) {
          for (const ownerKey of ownerKeys) {
            registry.set(`${ownerKey}::bsb:${param.getName()}`, {
              kind: 'channel',
              channel: pVar,
            });
          }
        }
      }
      registerBsbWidgetAliases(ownerKeys, ia.instr);
    }
  }

  // 3. Track Instruments (BSB)
  const score = data.getScore();
  for (const group of score) {
    if (!(group instanceof TrackLayerGroup)) continue;
    for (const track of group) {
      const instr = track.getInstrument();
      if (!instr || !instr.isEnabled()) continue;
      const ownerKey = `track:${group.getUniqueId()}:${track.getUniqueId()}`;
      if (instr instanceof BlueSynthBuilder) {
        for (const param of instr.getParameters()) {
          const pVar = resolveVarName(param);
          if (pVar) {
            registry.set(`${ownerKey}::bsb:${param.getName()}`, {
              kind: 'channel',
              channel: pVar,
            });
          }
        }
        registerBsbWidgetAliases([ownerKey], instr);
      }
    }
  }

  // 4. BlueX7 Bindings
  for (const b of blueX7Bindings ?? []) {
    const ownerIdentity = b.ownerIdentity;
    for (const [semanticKey, chName] of b.parameterChannels) {
      registry.set(`${ownerIdentity}::bluex7:${semanticKey}`, {
        kind: 'channel',
        channel: chName,
      });
      if (ownerIdentity.startsWith('arrangement:')) {
        const rawId = ownerIdentity.slice('arrangement:'.length);
        registry.set(`${rawId}::bluex7:${semanticKey}`, {
          kind: 'channel',
          channel: chName,
        });
      }
    }
    registry.set(`${ownerIdentity}::bluex7:voice`, {
      kind: 'automation',
      supportsCreate: true,
      supportsUpdate: true,
      supportsDelete: true,
    });
    if (ownerIdentity.startsWith('arrangement:')) {
      const rawId = ownerIdentity.slice('arrangement:'.length);
      registry.set(`${rawId}::bluex7:voice`, {
        kind: 'automation',
        supportsCreate: true,
        supportsUpdate: true,
        supportsDelete: true,
      });
    }
  }

  // 5. Score Automation
  for (const entry of getProjectParameterCatalog(data)) {
    registry.set(`score::${entry.parameter.getUniqueId()}`, {
      kind: 'automation',
      supportsCreate: true,
      supportsUpdate: true,
      supportsDelete: true,
    });
  }

  // 6. Generation-scoped Panner Bindings
  if (pannerBindings?.scoreLawChannel) {
    registry.set('mixer::panLawDb', { kind: 'channel', channel: pannerBindings.scoreLawChannel });
  }
  if (pannerBindings?.scoreBoostChannel) {
    registry.set('mixer::panOffCenterBoost', {
      kind: 'channel',
      channel: pannerBindings.scoreBoostChannel,
    });
  }
  if (pannerBindings?.channels && mixer.isEnabled()) {
    const channels = [
      ...mixer.getAllSourceChannels(),
      ...mixer.getSubChannels(),
      mixer.getMaster(),
    ];
    for (const channel of channels) {
      const binding = pannerBindings.channels.find(
        (candidate) => candidate.channelIdentity === channel.getRuntimeIdentity(),
      );
      if (binding) {
        // Display names and associations can collide; only the canonical editor owner
        // may address this channel's compiled mode control.
        registry.set(`${getMixerChannelSnapshotId(channel)}::stereoPanMode`, {
          kind: 'channel',
          channel: binding.modeChannel,
        });
      }
    }
  }

  return registry;
}
