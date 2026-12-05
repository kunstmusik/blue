import childProcess from 'node:child_process';
import { afterEach, expect, it, vi } from 'vite-plus/test';
import {
  resolveStockWindowsAudioPaths,
  STOCK_CSOUND_FILENAME_LIMIT,
} from './csound-windows-filename';

afterEach(() => vi.restoreAllMocks());

it('keeps verified ASCII drive and UNC paths without starting a host process', () => {
  const runner = vi.spyOn(childProcess, 'execFileSync');
  const drive = 'D:\\Recordings\\Take $1.wav';
  const share = '\\\\Studio\\Shared\\Take 2.wav';
  const relative = 'D:Take.wav';
  const directoryDevice = '\\\\.\\device';
  const resolved = resolveStockWindowsAudioPaths([drive, share, relative, directoryDevice]);

  expect(resolved.get(drive)).toEqual([...Buffer.from('D:/Recordings/Take $1.wav')]);
  expect(resolved.get(share)).toEqual([...Buffer.from('//Studio/Shared/Take 2.wav')]);
  expect(resolved.get(relative)).toBeNull();
  expect(resolved.get(directoryDevice)).toBeNull();
  expect(runner).not.toHaveBeenCalled();
});

it('batches only the necessary names as data and preserves returned narrow bytes and misses', () => {
  const latin = 'C:\\Recordings\\Töm $1 Room.wav';
  const needsShort = 'C:\\Recordings\\部屋.wav';
  const unrepresentable = 'C:\\Recordings\\🌅.wav';
  const ascii = 'C:\\Recordings\\ordinary.wav';
  const codePageBytes = Buffer.from('C:/Recordings/Töm $1 Room.wav', 'latin1');
  const shortBytes = Buffer.from('C:/Recordings/ROOM~1.WAV');
  const runner = vi
    .spyOn(childProcess, 'execFileSync')
    .mockReturnValueOnce(
      JSON.stringify([codePageBytes.toString('base64'), shortBytes.toString('base64'), null]),
    );

  const results = resolveStockWindowsAudioPaths([latin, needsShort, ascii, latin, unrepresentable]);
  expect(results.get(latin)).toEqual([...codePageBytes]);
  expect(results.get(needsShort)).toEqual([...shortBytes]);
  expect(results.get(ascii)).toEqual([...Buffer.from('C:/Recordings/ordinary.wav')]);
  expect(results.get(unrepresentable)).toBeNull();
  expect(runner).toHaveBeenCalledOnce();
  const [executable, args, options] = runner.mock.calls[0]!;
  expect(executable).toMatch(/System32\\WindowsPowerShell\\v1.0\\powershell\.exe$/i);
  expect(JSON.parse(String(options?.input))).toEqual({
    paths: [latin, needsShort, unrepresentable],
    maxFilenameBytes: 1023,
  });
  const command = Buffer.from((args as readonly string[]).at(-1)!, 'base64').toString('utf16le');
  expect(command).toContain('GetFileInformationByHandleEx');
  expect(command).not.toContain(latin);
});

it('requests an existing short spelling for a path that only exceeds the GEN01 limit', () => {
  const segment = 'Recordings'.repeat(20);
  const longPath = `C:\\${segment}\\${segment}\\${segment}\\take.wav`;
  const original = Buffer.from(longPath.replaceAll('\\', '/'));
  const shortPath = Buffer.from('C:/RECORD~1/RECORD~1/RECORD~1/take.wav');
  const runner = vi.spyOn(childProcess, 'execFileSync');
  expect(resolveStockWindowsAudioPaths([longPath]).get(longPath)).toEqual([...original]);
  expect(runner).not.toHaveBeenCalled();

  runner.mockReturnValueOnce(JSON.stringify([shortPath.toString('base64')]));
  expect(
    resolveStockWindowsAudioPaths([longPath], STOCK_CSOUND_FILENAME_LIMIT).get(longPath),
  ).toEqual([...shortPath]);
  expect(JSON.parse(String(runner.mock.calls[0]?.[2]?.input))).toEqual({
    paths: [longPath],
    maxFilenameBytes: STOCK_CSOUND_FILENAME_LIMIT,
  });

  runner.mockReturnValueOnce(JSON.stringify([original.toString('base64')]));
  expect(() => resolveStockWindowsAudioPaths([longPath], STOCK_CSOUND_FILENAME_LIMIT)).toThrow(
    /invalid Csound audio filename response/,
  );
});

it.each([
  JSON.stringify([]),
  JSON.stringify(['not a payload']),
  JSON.stringify([Buffer.alloc(1024, 97).toString('base64')]),
  JSON.stringify([Buffer.from([67, 58, 47, 129, 92, 46]).toString('base64')]),
])('rejects malformed native filename output %s', (output) => {
  vi.spyOn(childProcess, 'execFileSync').mockReturnValueOnce(output);
  expect(() => resolveStockWindowsAudioPaths(['C:\\Töm.wav'])).toThrow(
    /invalid Csound audio filename response/,
  );
});

it('distinguishes a failed resolver from a path with no safe spelling', () => {
  vi.spyOn(childProcess, 'execFileSync').mockImplementationOnce(() => {
    throw Object.assign(new Error('not found'), { code: 'ENOENT' });
  });
  expect(() => resolveStockWindowsAudioPaths(['C:\\Töm.wav'])).toThrow(
    /Check Windows PowerShell or relink/,
  );
});
