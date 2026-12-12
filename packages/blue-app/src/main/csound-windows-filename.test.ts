import childProcess from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { win32 } from 'node:path';
import { afterEach, beforeEach, expect, it, vi } from 'vite-plus/test';
import {
  resolveStockWindowsAudioPaths,
  resolveWindowsUtf8AudioPaths,
  STOCK_CSOUND_FILENAME_LIMIT,
} from './csound-windows-filename';

const realPlatform = Object.getOwnPropertyDescriptor(process, 'platform')!;
beforeEach(() => {
  Object.defineProperty(process, 'platform', { ...realPlatform, value: 'win32' });
  vi.stubEnv('SystemRoot', 'C:\\Windows');
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllEnvs();
  Object.defineProperty(process, 'platform', realPlatform);
});

function hostResult(stdout: string): childProcess.SpawnSyncReturns<string> {
  return { stdout, stderr: '', status: 0, signal: null, pid: 1, output: [null, stdout, ''] };
}

it('keeps verified ASCII drive and UNC paths without starting a host process', () => {
  const runner = vi.spyOn(childProcess, 'spawnSync');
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
    .spyOn(childProcess, 'spawnSync')
    .mockReturnValueOnce(
      hostResult(
        [codePageBytes.toString('base64'), shortBytes.toString('base64'), '-'].join('\r\n'),
      ),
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
    byteLimit: 1023,
  });
  const command = Buffer.from((args as readonly string[]).at(-1)!, 'base64').toString('utf16le');
  expect(command).toContain('GetFileInformationByHandleEx');
  expect(command).not.toContain(latin);
});

it('requests an identity-checked short spelling for paths over MAX_PATH', () => {
  const segment = 'Recordings'.repeat(20);
  const longPath = `C:\\${segment}\\${segment}\\${segment}\\take.wav`;
  const original = Buffer.from(longPath.replaceAll('\\', '/'));
  const shortPath = Buffer.from('C:/RECORD~1/RECORD~1/RECORD~1/take.wav');
  const runner = vi.spyOn(childProcess, 'spawnSync');
  runner.mockReturnValueOnce(hostResult(shortPath.toString('base64')));
  expect(resolveStockWindowsAudioPaths([longPath]).get(longPath)).toEqual([...shortPath]);
  expect(runner).toHaveBeenCalledOnce();

  runner.mockReturnValueOnce(hostResult(shortPath.toString('base64')));
  expect(
    resolveStockWindowsAudioPaths([longPath], STOCK_CSOUND_FILENAME_LIMIT).get(longPath),
  ).toEqual([...shortPath]);
  expect(JSON.parse(String(runner.mock.calls[1]?.[2]?.input))).toEqual({
    paths: [longPath],
    byteLimit: STOCK_CSOUND_FILENAME_LIMIT,
  });

  const command = Buffer.from(
    (runner.mock.calls[0]![1] as readonly string[]).at(-1)!,
    'base64',
  ).toString('utf16le');
  expect(command).toContain('GetShortPathNameW(widePath');
  expect(command).toContain('CreateFileW(Extended(original)');
  expect(command).toContain('CreateFileW(alias');
  runner.mockReturnValueOnce(hostResult(original.toString('base64')));
  expect(() => resolveStockWindowsAudioPaths([longPath], STOCK_CSOUND_FILENAME_LIMIT)).toThrow(
    /returned.*stock Csound Windows audio path/i,
  );
});

it('normalizes ordinary paths before the wide lookup while keeping the caller’s keys', () => {
  const direct = 'C:\\Recordings\\Room\\..\\.\\Töm.wav';
  const canonical = 'C:\\Recordings\\Töm.wav';
  const share = '\\\\Studio\\Shared\\Room\\\\..\\Töm.wav';
  const bytes = Buffer.from('C:/Recordings/TOM~1.WAV');
  const shareBytes = Buffer.from('//Studio/Shared/TOM~1.WAV');
  const runner = vi
    .spyOn(childProcess, 'spawnSync')
    .mockReturnValueOnce(
      hostResult([bytes, shareBytes].map((value) => value.toString('base64')).join('\n')),
    );
  const resolved = resolveStockWindowsAudioPaths([direct, canonical, share]);
  expect(resolved.get(direct)).toEqual([...bytes]);
  expect(resolved.get(canonical)).toEqual([...bytes]);
  expect(resolved.get(share)).toEqual([...shareBytes]);
  expect(JSON.parse(String(runner.mock.calls[0]?.[2]?.input)).paths).toEqual([
    canonical,
    '\\\\Studio\\Shared\\Töm.wav',
  ]);
});

it('resolves only ordinary drive and UNC files in the extended namespace', () => {
  const drive = '\\\\?\\C:\\Recordings\\take.wav';
  const share = '\\\\?\\UNC\\Studio\\Recordings\\take.wav';
  const device = '\\\\?\\GLOBALROOT\\Device\\file.wav';
  const driveBytes = Buffer.from('C:/Recordings/take.wav');
  const shareBytes = Buffer.from('//Studio/Recordings/take.wav');
  const runner = vi
    .spyOn(childProcess, 'spawnSync')
    .mockReturnValueOnce(
      hostResult([driveBytes, shareBytes].map((row) => row.toString('base64')).join('\n')),
    );

  const resolved = resolveWindowsUtf8AudioPaths([drive, share, device]);
  expect(resolved.get(drive)).toEqual([...driveBytes]);
  expect(resolved.get(share)).toEqual([...shareBytes]);
  expect(resolved.get(device)).toBeNull();
  expect(JSON.parse(String(runner.mock.calls[0]?.[2]?.input)).paths).toEqual([drive, share]);
});

it.runIf(realPlatform.value === 'win32')(
  'opens a real extended Windows file through a verified narrow spelling',
  () => {
    const directory = mkdtempSync(win32.join(tmpdir(), 'blue-path-'));
    const file = win32.join(directory, 'take.wav');
    const extended = win32.toNamespacedPath(file);
    try {
      const content = Buffer.from([4, 2]);
      writeFileSync(extended, content);
      const bytes = resolveWindowsUtf8AudioPaths([extended]).get(extended);
      expect(bytes).toBeTruthy();
      expect(readFileSync(Buffer.from(bytes!).toString('utf8'))).toEqual(content);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  },
);

it('uses UTF-8 directly or requests an identity-verified short spelling within the UTF-8 limit', () => {
  const original = win32.join('C:\\Recordings', 'Töm.wav');
  const longPath = win32.join(
    'C:\\Recordings',
    ...Array.from({ length: 4 }, () => 'ö'.repeat(70)),
    'Töm.wav',
  );
  const alias = 'C:/Recordings/ROOM~1/Töm.wav';
  const utf8Alias = Buffer.from(alias, 'utf8');
  const runner = vi.spyOn(childProcess, 'spawnSync');
  expect(resolveWindowsUtf8AudioPaths([original]).get(original)).toEqual([
    ...Buffer.from(original.replaceAll('\\', '/'), 'utf8'),
  ]);
  expect(runner).not.toHaveBeenCalled();

  runner.mockReturnValueOnce(hostResult(utf8Alias.toString('base64')));
  expect(
    resolveWindowsUtf8AudioPaths([longPath], STOCK_CSOUND_FILENAME_LIMIT).get(longPath),
  ).toEqual([...utf8Alias]);
  const [, args, options] = runner.mock.calls[0]!;
  expect(JSON.parse(String(options?.input))).toEqual({
    paths: [longPath],
    byteLimit: STOCK_CSOUND_FILENAME_LIMIT,
    utf8: true,
  });
  const command = Buffer.from((args as readonly string[]).at(-1)!, 'base64').toString('utf16le');
  expect(command).toContain('[Text.UTF8Encoding]::new($false, $true)');
  expect(command).toContain('encodedAlias != null && SameFile(path, alias)');

  runner.mockReturnValueOnce(hostResult(Buffer.from(alias, 'latin1').toString('base64')));
  expect(() => resolveWindowsUtf8AudioPaths([longPath], STOCK_CSOUND_FILENAME_LIMIT)).toThrow(
    /returned.*invalid UTF-8 Csound Windows audio path/i,
  );
  runner.mockReturnValueOnce(hostResult('-'));
  expect(
    resolveWindowsUtf8AudioPaths([longPath], STOCK_CSOUND_FILENAME_LIMIT).get(longPath),
  ).toBeNull();
});

it.each([
  '-\n-',
  'not a payload',
  Buffer.alloc(1024, 97).toString('base64'),
  Buffer.from([67, 58, 47, 129, 92, 46]).toString('base64'),
])('rejects malformed native filename output %s', (output) => {
  vi.spyOn(childProcess, 'spawnSync').mockReturnValueOnce(hostResult(output));
  expect(() => resolveStockWindowsAudioPaths(['C:\\Töm.wav'])).toThrow(
    /returned.*stock Csound Windows audio path/i,
  );
});

it('distinguishes a failed resolver from a path with no safe spelling', () => {
  vi.spyOn(childProcess, 'spawnSync').mockReturnValueOnce({
    ...hostResult(''),
    status: null,
    error: Object.assign(new Error('not found'), { code: 'ENOENT' }),
  });
  expect(() => resolveStockWindowsAudioPaths(['C:\\Töm.wav'])).toThrow(
    /Could not resolve stock Csound Windows audio paths/,
  );
});
