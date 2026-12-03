/** Run a project-relative generator with Blue-owned temporary filenames. Throws on a failed command or missing requested output. */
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
