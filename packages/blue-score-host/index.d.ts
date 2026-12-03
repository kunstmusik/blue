/**
 * Run a project-relative generator with Blue-owned temporary filenames. Throws if the command fails.
 * A requested $outfile must be written. For an empty score, truncate or replace the reserved file.
 * An empty original file whose modification time is unchanged is reported as unwritten.
 */
export function runExternalScoreCommand(
  commandLine: string,
  text: string,
  directory: string | null,
  env?: NodeJS.ProcessEnv,
): string;
export function formatExternalExecutionError(error: unknown): string;
export function prepareCommandLine(
  commandLine: string,
  inputName: string,
  outputName?: string,
): string;
export function shouldUseOutFile(commandLine: string): boolean;
