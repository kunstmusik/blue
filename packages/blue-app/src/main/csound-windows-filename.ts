import { resolveWindowsUtf8AudioPaths, WINDOWS_AUDIO_PATH_CHARACTER_LIMIT } from '@blue/score-host';

export {
  resolveStockWindowsAudioPaths,
  resolveWindowsUtf8AudioPaths,
  STOCK_CSOUND_FILENAME_LIMIT,
  WINDOWS_AUDIO_PATH_CHARACTER_LIMIT,
} from '@blue/score-host';

export const DISKIN2_FILENAME_LIMIT = 1023;

export function needsWindowsReaderSpelling(filename: string, limit = DISKIN2_FILENAME_LIMIT) {
  return (
    filename.length > WINDOWS_AUDIO_PATH_CHARACTER_LIMIT ||
    filename.replaceAll('\\', '/').startsWith('//?/') ||
    Buffer.byteLength(filename, 'utf8') > limit
  );
}

/** Resolve a Csound-facing UTF-8 spelling for a file that the host already opened. */
export function blueEngineReaderFilename(nativePath: string) {
  if (process.platform !== 'win32') return nativePath;
  if (!needsWindowsReaderSpelling(nativePath)) return nativePath.replaceAll('\\', '/');
  const bytes = resolveWindowsUtf8AudioPaths([nativePath]).get(nativePath);
  if (!bytes?.length) {
    throw new Error('Use an audio path Windows Csound can open: ' + nativePath);
  }
  return Buffer.from(bytes).toString('utf8');
}
