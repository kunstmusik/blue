import { readFile } from 'node:fs/promises';

type ReadText = (filePath: string, encoding: 'utf8') => Promise<string>;

/** The dialog and filesystem use native paths. XML admission runs before the project commit. */
export async function readArrangementInstrumentImport(
  selection: { readonly canceled: boolean; readonly filePaths: readonly string[] },
  readText: ReadText = readFile,
): Promise<string | null> {
  const path = selection.canceled ? undefined : selection.filePaths[0];
  return path === undefined ? null : readText(path, 'utf8');
}
