// SPDX-License-Identifier: MIT
const { isUtf8 } = require('node:buffer');
const childProcess = require('node:child_process');
const { win32 } = require('node:path');

const STOCK_CSOUND_FILENAME_LIMIT = 511;
const WINDOWS_AUDIO_PATH_CHARACTER_LIMIT = 259;

// Win32 contracts used by this original adapter:
// https://learn.microsoft.com/windows/win32/api/winnls/nf-winnls-getacp
// https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-getshortpathnamew
// https://learn.microsoft.com/windows/win32/fileio/maximum-file-path-limitation
// https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-createfilew
// https://learn.microsoft.com/windows/win32/api/winbase/ns-winbase-file_id_info
// https://learn.microsoft.com/windows/win32/api/minwinbase/ne-minwinbase-file_info_by_handle_class
// https://learn.microsoft.com/dotnet/api/system.text.encoding.getencoding
const encoder = String.raw`
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

public static class BlueAudioPath {
    [DllImport("kernel32.dll")]
    private static extern uint GetACP();

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern uint GetShortPathNameW(string input, StringBuilder output, uint size);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern SafeFileHandle CreateFileW(string path, uint access, uint share,
        IntPtr security, uint disposition, uint flags, IntPtr template);

    // FILE_ID_INFO is a volume serial number followed by a 128-bit file ID.
    [StructLayout(LayoutKind.Sequential)]
    private struct FileIdentity {
        public ulong Volume;
        public ulong Low;
        public ulong High;
    }

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetFileInformationByHandleEx(
        SafeFileHandle handle, int informationClass, out FileIdentity identity, uint size);

    public static Encoding GetAnsiEncoding() {
        return Encoding.GetEncoding((int)GetACP(),
            EncoderFallback.ExceptionFallback, DecoderFallback.ExceptionFallback);
    }

    private static string Encode(string path, int limit, int maxCharacters, Encoding encoding) {
        if (path.Length > maxCharacters || path.StartsWith(@"\\?\")) return null;
        string playbackPath = path.Replace('\\', '/');
        try {
            byte[] bytes = encoding.GetBytes(playbackPath);
            // Csound can interpret this byte as a separator even inside a multibyte character.
            if (bytes.Length <= limit && Array.IndexOf(bytes, (byte)0x5c) < 0
                && encoding.GetString(bytes) == playbackPath) {
                return Convert.ToBase64String(bytes);
            }
        } catch (EncoderFallbackException) {
        } catch (DecoderFallbackException) {
        }
        return null;
    }

    private static string Extended(string path) {
        path = path.Replace('/', '\\');
        if (path.StartsWith(@"\\?\")) return path;
        return path.StartsWith(@"\\") ? @"\\?\UNC\" + path.Substring(2) : @"\\?\" + path;
    }

    private static string ShortName(string path) {
        string widePath = Extended(path);
        uint required = GetShortPathNameW(widePath, null, 0);
        if (required == 0) return null;
        var buffer = new StringBuilder((int)required);
        uint written = GetShortPathNameW(widePath, buffer, required);
        if (written == 0 || written >= required) return null;
        string name = buffer.ToString();
        if (name.StartsWith(@"\\?\UNC\", StringComparison.OrdinalIgnoreCase))
            return @"\\" + name.Substring(8);
        return name.StartsWith(@"\\?\") ? name.Substring(4) : name;
    }

    private static bool SameFile(string original, string alias) {
        const int fileIdInfo = 18;
        const uint readAttributes = 0x80;
        const uint shareReadWriteDelete = 7;
        const uint openExisting = 3;
        uint size = (uint)Marshal.SizeOf(typeof(FileIdentity));
        using (var source = CreateFileW(Extended(original), readAttributes, shareReadWriteDelete,
            IntPtr.Zero, openExisting, 0, IntPtr.Zero))
        using (var candidate = CreateFileW(alias, readAttributes, shareReadWriteDelete,
            IntPtr.Zero, openExisting, 0, IntPtr.Zero)) {
            FileIdentity left, right;
            return !source.IsInvalid && !candidate.IsInvalid
                && GetFileInformationByHandleEx(source, fileIdInfo, out left, size)
                && GetFileInformationByHandleEx(candidate, fileIdInfo, out right, size)
                && left.Volume == right.Volume && left.Low == right.Low && left.High == right.High;
        }
    }

    public static string Resolve(string path, int limit, int maxCharacters, Encoding encoding) {
        path = path.Replace('/', '\\');
        string direct = Encode(path, limit, maxCharacters, encoding);
        if (direct != null) return direct;
        string alias = ShortName(path);
        if (alias == null) return "-";
        string encodedAlias = Encode(alias, limit, maxCharacters, encoding);
        return encodedAlias != null && SameFile(path, alias) ? encodedAlias : "-";
    }
}
'@
$inputReader = [IO.StreamReader]::new([Console]::OpenStandardInput(), [Text.Encoding]::UTF8)
$request = ConvertFrom-Json -InputObject ($inputReader.ReadToEnd())
$encoding = if ($request.utf8) {
    [Text.UTF8Encoding]::new($false, $true)
} else {
    [BlueAudioPath]::GetAnsiEncoding()
}
foreach ($path in $request.paths) {
    [Console]::WriteLine([BlueAudioPath]::Resolve($path, $request.byteLimit, ${WINDOWS_AUDIO_PATH_CHARACTER_LIMIT}, $encoding))
}
`;

/** Resolve host-verified absolute playback paths for stock Windows Csound's narrow reader. */
function resolveStockWindowsAudioPaths(paths, byteLimit = 1023) {
  return resolveWindowsAudioPaths(paths, byteLimit, false);
}

/** Resolve host-verified absolute playback paths for a UTF-8 Windows consumer. */
function resolveWindowsUtf8AudioPaths(paths, byteLimit = 1023) {
  return resolveWindowsAudioPaths(paths, byteLimit, true);
}

function resolveWindowsAudioPaths(paths, byteLimit, utf8) {
  const result = new Map();
  if (process.platform !== 'win32') return result;

  const validLimit = Number.isInteger(byteLimit) && byteLimit > 0 && byteLimit <= 0x7fffffff;
  const unresolved = new Map();
  for (const path of new Set(paths)) {
    result.set(path, null);
    if (!validLimit || path.includes('\0') || !path.isWellFormed()) continue;
    const portable = path.replaceAll('\\', '/');
    const namespaced = portable.startsWith('//?/');
    if (namespaced && !/^\/\/\?\/(?:[a-z]:\/|UNC\/[^/]+\/[^/]+\/)/i.test(portable)) continue;
    const { root } = win32.parse(portable);
    if (!root || root === '/' || portable.startsWith('//./') || !win32.isAbsolute(portable))
      continue;
    // Ordinary paths have Win32 traversal semantics. Normalize before adding a wide prefix.
    const native = namespaced ? portable.replaceAll('/', '\\') : win32.normalize(path);
    const normalized = native.replaceAll('\\', '/');
    const byteLength = Buffer.byteLength(normalized, 'utf8');
    if (
      !namespaced &&
      normalized.length <= WINDOWS_AUDIO_PATH_CHARACTER_LIMIT &&
      byteLength <= byteLimit &&
      (utf8 || byteLength === normalized.length)
    ) {
      result.set(path, Array.from(Buffer.from(normalized, 'utf8')));
    } else {
      const originalPaths = unresolved.get(native) ?? [];
      originalPaths.push(path);
      unresolved.set(native, originalPaths);
    }
  }
  if (!unresolved.size) return result;
  const nativePaths = [...unresolved.keys()];

  const { SystemRoot } = process.env;
  const powershell = SystemRoot
    ? win32.join(SystemRoot, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe')
    : 'powershell.exe';
  const encodedCommand = Buffer.from(encoder, 'utf16le').toString('base64');
  const { error, status, stdout, stderr } = childProcess.spawnSync(
    powershell,
    ['-NoLogo', '-NoProfile', '-NonInteractive', '-EncodedCommand', encodedCommand],
    {
      input: JSON.stringify({ paths: nativePaths, byteLimit, ...(utf8 && { utf8 }) }),
      encoding: 'utf8',
      timeout: 30_000,
      windowsHide: true,
    },
  );
  const filename = utf8 ? 'UTF-8 Csound Windows audio path' : 'stock Csound Windows audio path';
  if (error) throw new Error(`Could not resolve ${filename}s.`, { cause: error });
  if (status !== 0) {
    const detail = stderr?.trim();
    throw new Error(
      `PowerShell failed to resolve ${filename}s` +
        (detail ? `.\n${detail}` : ` (exit status ${status}).`),
    );
  }
  const rows = stdout?.trim().split(/\r?\n/) ?? [];
  if (rows.length !== nativePaths.length) {
    throw new Error(`PowerShell returned the wrong number of ${filename}s.`);
  }
  for (const [index, row] of rows.entries()) {
    if (row === '-') continue;
    const bytes = Buffer.from(row, 'base64');
    if (
      bytes.subarray(0, 4).equals(Buffer.from('//?/')) ||
      bytes.subarray(0, 4).equals(Buffer.from('//./')) ||
      !bytes.length ||
      bytes.length > byteLimit ||
      bytes.includes(0) ||
      bytes.includes(0x5c) ||
      (utf8 && !isUtf8(bytes)) ||
      bytes.toString('base64') !== row
    ) {
      throw new Error(`PowerShell returned an invalid ${filename}.`);
    }
    const spelling = Array.from(bytes);
    for (const path of unresolved.get(nativePaths[index])) result.set(path, spelling);
  }
  return result;
}

module.exports = {
  STOCK_CSOUND_FILENAME_LIMIT,
  WINDOWS_AUDIO_PATH_CHARACTER_LIMIT,
  resolveStockWindowsAudioPaths,
  resolveWindowsUtf8AudioPaths,
};
