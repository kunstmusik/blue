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
/**
 * Runs a project-relative generator with the synchronous runner's shell and file semantics.
 * Cancels execution and cleans up reserved files before settling on timeout or abort.
 */
export function runExternalScoreCommandAsync(
  commandLine: string,
  text: string,
  directory: string | null,
  options?: {
    env?: NodeJS.ProcessEnv;
    signal?: AbortSignal;
    timeoutMs?: number;
  },
): Promise<string>;
export function formatExternalExecutionError(error: unknown): string;
export function prepareCommandLine(
  commandLine: string,
  inputName: string,
  outputName?: string,
): string;
export function shouldUseOutFile(commandLine: string): boolean;

/** Maximum filename bytes accepted by the stock Csound GEN01 loader. */
export const STOCK_CSOUND_FILENAME_LIMIT: 511;

/** Maximum characters for a portable unprefixed Windows Csound path (excluding the terminator). */
export const WINDOWS_AUDIO_PATH_CHARACTER_LIMIT: 259;

/**
 * Resolve verified, absolute native Windows paths to their forward-slash ANSI playback bytes.
 * The map preserves each input key and gives it `null` if a lossless spelling within `byteLimit`
 * (default 1023) is unavailable. An existing short spelling can be used after verifying file identity.
 * Returns an empty map on other platforms.
 * @throws If the Windows filename lookup could not run or returned an invalid reply.
 */
export function resolveStockWindowsAudioPaths(
  paths: Iterable<string>,
  byteLimit?: number,
): ReadonlyMap<string, readonly number[] | null>;

/** Same verified Windows filename lookup for a UTF-8 consumer. */
export function resolveWindowsUtf8AudioPaths(
  paths: Iterable<string>,
  byteLimit?: number,
): ReadonlyMap<string, readonly number[] | null>;
