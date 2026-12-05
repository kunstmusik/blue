import childProcess from 'node:child_process';
import { win32 } from 'node:path';

// Stock Csound's GEN01 has the tightest filename buffer at 512 bytes including the terminator.
export const STOCK_CSOUND_FILENAME_LIMIT = 511;
const stockFileOpcodeFilenameLimit = 1023;
const windowsPowerShell = 'System32\\WindowsPowerShell\\v1.0\\powershell.exe';

// Use Windows PowerShell's .NET Framework to resolve the system ANSI code page.
// Use the original filename whenever possible, then try its existing short name.
const encodeWindowsFilenames = String.raw`
$ErrorActionPreference = 'Stop'
$reader = [IO.StreamReader]::new([Console]::OpenStandardInput(), [Text.UTF8Encoding]::new($false, $true))
$request = ConvertFrom-Json -InputObject ($reader.ReadToEnd())
$paths = @($request.paths)
$maximum = [int]$request.maxFilenameBytes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

public static class AudioFilename {
    private const uint GenericRead = 0x80000000;
    private const uint ShareReadWriteDelete = 7;
    private const uint OpenExisting = 3;
    private const int FileIdInfo = 18;
    private static readonly Encoding NarrowEncoding =
        Encoding.GetEncoding(0, EncoderFallback.ExceptionFallback, DecoderFallback.ExceptionFallback);

    [StructLayout(LayoutKind.Sequential)]
    private struct FileIdentity {
        public ulong Volume, Low, High;
    }

    [DllImport("kernel32.dll", ExactSpelling = true)]
    private static extern SafeFileHandle CreateFileA(byte[] path, uint access, uint share,
        IntPtr security, uint disposition, uint flags, IntPtr template);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern SafeFileHandle CreateFileW(string path, uint access, uint share,
        IntPtr security, uint disposition, uint flags, IntPtr template);

    [DllImport("kernel32.dll", ExactSpelling = true)]
    private static extern bool GetFileInformationByHandleEx(SafeFileHandle handle,
        int type, out FileIdentity info, uint size);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern uint GetShortPathNameW(string path, StringBuilder result, uint capacity);

    public static string ShortPath(string path) {
        uint capacity = GetShortPathNameW(path, null, 0);
        if (capacity == 0) return null;
        StringBuilder result = new StringBuilder((int)capacity);
        uint length = GetShortPathNameW(path, result, capacity);
        return length > 0 && length < capacity ? result.ToString() : null;
    }

    private static bool OpensOriginal(string original, byte[] bytes) {
        byte[] terminated = new byte[bytes.Length + 1];
        Array.Copy(bytes, terminated, bytes.Length);
        using (SafeFileHandle wide = CreateFileW(original, GenericRead, ShareReadWriteDelete,
            IntPtr.Zero, OpenExisting, 0, IntPtr.Zero))
        using (SafeFileHandle narrow = CreateFileA(terminated, GenericRead, ShareReadWriteDelete,
            IntPtr.Zero, OpenExisting, 0, IntPtr.Zero)) {
            if (wide.IsInvalid || narrow.IsInvalid) return false;
            FileIdentity a, b;
            uint size = (uint)Marshal.SizeOf(typeof(FileIdentity));
            return GetFileInformationByHandleEx(wide, FileIdInfo, out a, size) &&
                GetFileInformationByHandleEx(narrow, FileIdInfo, out b, size) &&
                (a.Low != 0 || a.High != 0) && a.Volume == b.Volume && a.Low == b.Low && a.High == b.High;
        }
    }

    public static string Encode(string original, string spelling, int maxFilenameBytes) {
        string forward = spelling.Replace('\\', '/');
        try {
            byte[] bytes = NarrowEncoding.GetBytes(forward);
            if (bytes.Length <= maxFilenameBytes && Array.IndexOf(bytes, (byte)0) < 0 &&
                Array.IndexOf(bytes, (byte)92) < 0 &&
                String.Equals(forward, NarrowEncoding.GetString(bytes), StringComparison.Ordinal) &&
                OpensOriginal(original, bytes)) {
                return Convert.ToBase64String(bytes);
            }
        } catch (EncoderFallbackException) {
            // This code page has no spelling for the path.
        }
        return null;
    }
}
'@

$results = [object[]]::new($paths.Count)
for ($i = 0; $i -lt $paths.Count; $i++) {
    $path = $paths[$i]
    $result = [AudioFilename]::Encode($path, $path, $maximum)
    if ($null -eq $result) {
        $shortPath = [AudioFilename]::ShortPath($path)
        if ($shortPath -and $shortPath -cne $path) { $result = [AudioFilename]::Encode($path, $shortPath, $maximum) }
    }
    $results[$i] = $result
}
[Console]::WriteLine((ConvertTo-Json -InputObject $results -Compress))
`;

/**
 * Encodes resolved absolute Windows audio filenames for stock Csound's narrow readers.
 * The byte limit excludes the terminator. GEN01 callers must supply the smaller limit.
 * A null result means there is no verified original spelling that fits the limit.
 */
export function resolveStockWindowsAudioPaths(
  paths: readonly string[],
  maxFilenameBytes = stockFileOpcodeFilenameLimit,
): ReadonlyMap<string, readonly number[] | null> {
  if (
    !Number.isSafeInteger(maxFilenameBytes) ||
    maxFilenameBytes < 1 ||
    maxFilenameBytes > stockFileOpcodeFilenameLimit
  ) {
    throw new RangeError('The stock Csound filename limit must be between 1 and 1023 bytes.');
  }
  const resolved = new Map<string, readonly number[] | null>();
  const needsHost: string[] = [];
  for (const path of new Set(paths)) {
    resolved.set(path, null);
    const forward = path.replaceAll('\\', '/');
    const utf8 = Buffer.from(forward, 'utf8');
    const absolute = /^(?:[a-z]:\/|\/\/[^?./][^/]*\/[^/]+\/)/i.test(forward);
    if (!absolute || forward.includes('\0') || utf8.toString('utf8') !== forward) continue;
    if (utf8.length <= maxFilenameBytes && utf8.every((byte) => byte < 128)) {
      resolved.set(path, [...utf8]);
    } else {
      needsHost.push(path);
    }
  }
  if (needsHost.length === 0) return resolved;

  let values: unknown;
  const powershell = win32.join(process.env.SystemRoot ?? 'C:\\Windows', windowsPowerShell);
  try {
    const output = childProcess.execFileSync(
      powershell,
      [
        '-NoLogo',
        '-NoProfile',
        '-NonInteractive',
        '-EncodedCommand',
        Buffer.from(encodeWindowsFilenames, 'utf16le').toString('base64'),
      ],
      {
        input: Buffer.from(JSON.stringify({ paths: needsHost, maxFilenameBytes }), 'utf8'),
        encoding: 'utf8',
        windowsHide: true,
        timeout: 15_000,
        maxBuffer: Math.max(1024 * 1024, needsHost.length * maxFilenameBytes * 2),
        stdio: ['pipe', 'pipe', 'pipe'],
      },
    );
    values = JSON.parse(output);
  } catch (error) {
    throw new Error(
      'Could not resolve audio filenames through Windows PowerShell. Check Windows PowerShell or relink the audio to an ASCII path.',
      { cause: error },
    );
  }
  const invalidResponse = 'Windows PowerShell returned an invalid Csound audio filename response.';
  if (!Array.isArray(values) || values.length !== needsHost.length)
    throw new Error(invalidResponse);
  for (const [index, value] of values.entries()) {
    if (value === null) continue;
    if (typeof value !== 'string') throw new Error(invalidResponse);
    const bytes = Buffer.from(value, 'base64');
    if (
      bytes.length === 0 ||
      bytes.length > maxFilenameBytes ||
      bytes.includes(0) ||
      bytes.includes(92) ||
      bytes.toString('base64') !== value
    ) {
      throw new Error(invalidResponse);
    }
    resolved.set(needsHost[index]!, [...bytes]);
  }
  return resolved;
}
