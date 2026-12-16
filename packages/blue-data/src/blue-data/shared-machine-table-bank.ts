import type { RenderCsdResult } from './csd-policy';
import { compileMachineTables } from './shared-machine-tables';

/** Fixed tables generated once per canonical Machine for a shared orchestra. */
export interface SharedMachineTableBank {
  /** Identity shared by linked placements. */
  readonly ownerId: string;
  /** Display name for source media diagnostics. */
  readonly name: string;
  /** Private suffix used to bind the same symbols on later preparations. */
  readonly namespace: string;
  /** Qualified, widget-expanded startup declarations in dependency order. */
  readonly startup: string;
  /** File-backed table inputs for host preflight. */
  readonly files: readonly {
    /** Authored filename after widget expansion. */
    readonly path: string;
    /** Requested initial position in the recording. */
    readonly skipSeconds: number;
  }[];
}

// Only a cold Score (including a cold selection) can allocate a bank. All other
// callers bind against the complete installed inventory, even for a subset.
export function machineTableRegistry(installed: readonly SharedMachineTableBank[] | undefined) {
  const banks = new Map(installed?.map((bank) => [bank.ownerId, bank]));
  return {
    bind(ownerId: string, name: string, globalOrc: string, source: string) {
      const existing = banks.get(ownerId);
      const namespace = existing?.namespace ?? 'mt' + (banks.size + 1);
      const { startup, body, files } = compileMachineTables(globalOrc, source, namespace);
      if (existing || (installed && startup)) {
        if (existing?.startup !== startup)
          throw new Error(`Reopen Project Audio to load the updated tables for Machine “${name}”.`);
      } else if (startup) {
        banks.set(ownerId, { ownerId, namespace, name, startup, files });
      }
      return { body, startup };
    },
    finish(startup: RenderCsdResult, signature: string) {
      if (!banks.size) return { startup, startupDependencySignature: signature };
      const end = startup.csdText.indexOf('</CsInstruments>');
      if (
        end < 0 ||
        end !== startup.csdText.lastIndexOf('</CsInstruments>') ||
        /\bgiBlueMachineTable_/.test(startup.csdText)
      )
        throw new Error('Cannot install private Machine tables in this orchestra.');
      const machineTables = [...banks.values()];
      const declarations = machineTables.map((bank) => bank.startup).join('\n');
      const csdText =
        startup.csdText.slice(0, end) + '\n' + declarations + '\n' + startup.csdText.slice(end);
      const startupDependencySignature = JSON.stringify([
        signature,
        machineTables.map((bank) => [bank.ownerId, bank.startup]),
      ]);
      return {
        startup: { ...startup, csdText, machineTables, startupDependencySignature },
        startupDependencySignature,
      };
    },
  };
}
