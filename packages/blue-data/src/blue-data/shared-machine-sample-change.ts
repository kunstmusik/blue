import type { BlueSynthBuilder } from '../instruments/blue-synth-builder';
import { BSBFileSelector } from '../instruments/blue-synth-builder/bsb-file-selector';
import { collectBsbWidgets } from '../instruments/blue-synth-builder/bsb-identity';
import type { SharedMachineTableBank } from './shared-machine-table-bank';
import {
  compileMachineTables,
  hasMachineStartupTableDependency,
  isReplaceableMachineSamplePath,
  machineSampleGlobalName,
  readCompiledMachineTables,
  readReplaceableMachineSample,
  sameMachineSampleArguments,
} from './shared-machine-tables';

function fixedInstrumentCopy(model: BlueSynthBuilder) {
  const instrument = model.deepCopy('history');
  for (const parameter of instrument.getParameters()) parameter.setCompilationVarName('');
  return instrument;
}

function bindFileWidgets(instrument: BlueSynthBuilder, namespace: string, startup: string) {
  const files = new Map<string, { id: string; path: string }>();
  for (const widget of collectBsbWidgets(instrument.getGraphicInterface().getRootGroup())) {
    if (!(widget instanceof BSBFileSelector) || widget.stringChannelEnabled || !widget.id) continue;
    const path = widget.fileName.replaceAll('\\', '/');
    if (!isReplaceableMachineSamplePath(path)) continue;
    const marker = `__blue_machine_sample_${files.size}.wav`;
    widget.setPresetValue(marker);
    files.set(marker, { id: widget.id, path });
  }
  if (!files.size) return {};

  // A probe must change the entire literal operand and leave the rest of the
  // declaration intact. Matching filename text alone would also admit authored
  // literals and replacements supplied by other kinds of widgets.
  const marked = compileMachineTables(instrument.generateGlobalOrc() ?? '', '', namespace).startup;
  const markedTables = readCompiledMachineTables(marked);
  const tables = readCompiledMachineTables(startup);
  if (markedTables.length !== tables.length) return {};

  const bindings: Record<string, string> = {};
  for (const [index, { name, args }] of tables.entries()) {
    const probe = markedTables[index]!;
    if (probe.name !== name || !sameMachineSampleArguments(args, probe.args)) continue;
    const file = readReplaceableMachineSample(args);
    const markedFile = readReplaceableMachineSample(probe.args);
    const widget = markedFile && files.get(markedFile.path);
    if (widget && file?.path === widget.path && markedFile?.path !== file.path)
      bindings[name] = widget.id;
  }
  return bindings;
}

export function collectMachineSampleWidgets(
  model: BlueSynthBuilder,
  namespace: string,
  startup: string,
) {
  try {
    return bindFileWidgets(fixedInstrumentCopy(model), namespace, startup);
  } catch {
    // A declaration can be valid for a cold bank without supporting a probe.
    return {};
  }
}

/**
 * Prepares a filename-only change to a Machine's deferred, header-based GEN01
 * tables. The bank's installed startup and its dependency signature stay fixed.
 * @param bank - Installed bank with the currently accepted sample binding.
 * @param model - Candidate instrument, read through a detached copy.
 * @param namespace - Fresh identifier for this load. Use a letter followed by
 * up to 63 letters, digits or underscores, unique across loads in the session.
 * @returns A candidate binding and only the declarations and files requiring a
 * new load. Existing private definitions keep their prior table symbols.
 * Returns undefined for an unchanged startup or an unsupported difference.
 */
export function prepareMachineSampleChange(
  bank: SharedMachineTableBank,
  model: BlueSynthBuilder,
  namespace: string,
):
  | {
      /** Bank to use for new definitions once the returned declarations are installed. */
      bank: SharedMachineTableBank;
      /** Private GEN01 declarations to install, empty when returning to resident tables. */
      declarations: string;
      /** New source media and skip positions to validate before installation. */
      files: readonly {
        /** Expanded filename using Csound path separators. */
        path: string;
        /** Requested initial position in the recording, in seconds. */
        skipSeconds: number;
        /** Selected source channel, with zero requesting all channels. */
        channel: number;
      }[];
    }
  | undefined {
  if (!bank.sampleWidgets) return undefined;
  try {
    const instrument = fixedInstrumentCopy(model);
    const active = bank.sampleBinding?.startup ?? bank.startup;
    const startup = compileMachineTables(
      instrument.generateGlobalOrc() ?? '',
      '',
      bank.namespace,
    ).startup;
    if (startup === active) return undefined;

    const original = readCompiledMachineTables(bank.startup);
    const previous = readCompiledMachineTables(active);
    const candidate = readCompiledMachineTables(startup);
    if (previous.length !== candidate.length || original.length !== candidate.length)
      return undefined;

    const widgets = bindFileWidgets(instrument, bank.namespace, startup);
    const aliases = { ...bank.sampleBinding?.aliases };
    const declarations: string[] = [];
    const files: { path: string; skipSeconds: number; channel: number }[] = [];
    const changes = new Set<string>();
    for (const [index, { name, line, args }] of candidate.entries()) {
      const prior = previous[index]!;
      if (prior.line === line) continue;
      const file = readReplaceableMachineSample(args);
      if (
        !file ||
        !widgets[name] ||
        widgets[name] !== bank.sampleWidgets[name] ||
        prior.name !== name ||
        !sameMachineSampleArguments(prior.args, args) ||
        !readReplaceableMachineSample(prior.args)
      ) {
        return undefined;
      }
      changes.add(name);
      if (line === original[index]!.line) {
        delete aliases[name];
        continue;
      }
      const alias = machineSampleGlobalName(name, namespace);
      if (Object.values(aliases).includes(alias)) return undefined;
      aliases[name] = alias;
      declarations.push(alias + ' ftgen ' + args.join(', '));
      files.push(file);
    }
    if (candidate.some(({ args }) => hasMachineStartupTableDependency(args, changes)))
      return undefined;
    return {
      bank: {
        ...bank,
        sampleBinding: Object.keys(aliases).length ? { startup, aliases } : undefined,
      },
      declarations: declarations.join('\n'),
      files,
    };
  } catch {
    return undefined;
  }
}
