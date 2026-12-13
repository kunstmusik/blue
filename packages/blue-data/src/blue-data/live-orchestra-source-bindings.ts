import type { Parameter } from '../automation/parameter';
import { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { collectBSBWidgetReplacements } from '../instruments/blue-synth-builder/bsb-compilation-unit';
import { GenericInstrument } from '../instruments/generic-instrument';
import type { Instrument } from '../instruments/instrument';
import { compiledInstrumentOpcodeRenames } from '../opcodes/udo-utilities';

/** Ordered immutable pairs of authored names and their compiled replacements. */
export type LiveOrchestraNameBindings = readonly (readonly [string, string])[];

/** Startup widget substitutions and the engine symbols that supply their values. */
export interface LiveOrchestraWidgetBindings {
  /** Widget parameter names paired with their compiled automation symbols. */
  readonly parameters: LiveOrchestraNameBindings;
  /** String widget names paired with their compiled channel symbols. */
  readonly strings: LiveOrchestraNameBindings;
  /** Tokens paired with replacement text, in compilation order. */
  readonly replacements: LiveOrchestraNameBindings;
}

/** Render-scoped dependencies available to a replacement for an existing instrument. */
export interface LiveOrchestraSourceBindings {
  /** Authored instrument contribution to the global orchestra. */
  readonly globalOrchestra: string;
  /** Authored instrument contribution to the startup score. */
  readonly globalScore: string;
  /** Csound source for the instrument's authored UDO list before renaming. */
  readonly opcodeDefinitions: string;
  /** Authored UDO names paired with their names in the generated startup orchestra. */
  readonly opcodeRenames: LiveOrchestraNameBindings;
  /** Widget bindings present on the startup instrument. */
  readonly widgets?: LiveOrchestraWidgetBindings;
}

function freezeBindings(values: Iterable<readonly [string, string]>): LiveOrchestraNameBindings {
  return Object.freeze(Array.from(values, ([key, value]) => Object.freeze([key, value] as const)));
}

function authoredContributions(instrument: BlueSynthBuilder | GenericInstrument) {
  return {
    globalOrchestra: instrument.getGlobalOrc(),
    globalScore: instrument.getGlobalSco(),
    opcodeDefinitions: instrument.getOpcodeList().toString(),
  };
}

// Called just before ordinary CSD generation so these are the same names
// the emitted instrument uses, including any deduplication and collision renames.
export function captureLiveOrchestraSourceBindings(
  instrument: Instrument,
  instrumentParameters?: Parameter[],
): LiveOrchestraSourceBindings | undefined {
  if (!(instrument instanceof GenericInstrument || instrument instanceof BlueSynthBuilder))
    return undefined;
  const contributions = authoredContributions(instrument);
  const opcodeRenames = freezeBindings(compiledInstrumentOpcodeRenames.get(instrument) ?? []);
  const widgets =
    instrument instanceof BlueSynthBuilder
      ? captureWidgets(instrument, instrumentParameters ?? instrument.getParameters())
      : undefined;
  if (Object.values(contributions).some(Boolean) || opcodeRenames.length || widgets) {
    return Object.freeze({ ...contributions, opcodeRenames, ...(widgets && { widgets }) });
  }
}

function captureWidgets(
  instrument: BlueSynthBuilder,
  parameters: Parameter[],
): LiveOrchestraWidgetBindings | undefined {
  const replacements = freezeBindings(
    collectBSBWidgetReplacements(instrument.getGraphicInterface(), parameters).entries(),
  );
  if (!replacements.length) return undefined;
  return Object.freeze({
    parameters: freezeBindings(
      parameters.flatMap((parameter) => {
        const channel = parameter.getCompilationVarName();
        return channel ? [[parameter.getName(), channel] as const] : [];
      }),
    ),
    strings: freezeBindings(
      instrument
        .getStringChannels()
        .flatMap(({ objectName, channelName }) =>
          channelName ? [[objectName, channelName] as const] : [],
        ),
    ),
    replacements,
  });
}

export function hasMatchingLiveOrchestraContributions(
  instrument: BlueSynthBuilder | GenericInstrument,
  bindings: LiveOrchestraSourceBindings | undefined,
): boolean {
  const authored = authoredContributions(instrument);
  return (
    authored.globalOrchestra === (bindings?.globalOrchestra ?? '') &&
    authored.globalScore === (bindings?.globalScore ?? '') &&
    authored.opcodeDefinitions === (bindings?.opcodeDefinitions ?? '')
  );
}

// Recreate the startup replacements on a detached copy. Values that already
// have a parameter or string channel keep their compiled name even as the
// user adjusts their value. A changed compile-time replacement is a dependency edit.
export function expandLiveOrchestraWidgets(
  instrument: BlueSynthBuilder,
  body: string,
  startup: LiveOrchestraWidgetBindings | undefined,
): string | undefined {
  const candidate = instrument.deepCopy('history');
  const parameterChannels = new Map(startup?.parameters);
  const stringChannels = new Map(startup?.strings);
  const parameters = candidate.getParameters();
  for (const parameter of parameters)
    parameter.setCompilationVarName(parameterChannels.get(parameter.getName()) ?? '');
  for (const channel of candidate.getStringChannels())
    channel.channelName = stringChannels.get(channel.objectName) ?? null;
  const unit = collectBSBWidgetReplacements(candidate.getGraphicInterface(), parameters);
  const entries = [...unit.entries()];
  const installed = startup?.replacements ?? [];
  if (
    entries.length !== installed.length ||
    entries.some(([key, value], index) => {
      const prior = installed[index]!;
      return prior[0] !== key || prior[1] !== value;
    })
  )
    return undefined;
  return unit.replaceBSBValues(body);
}
