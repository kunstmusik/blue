// SPDX-License-Identifier: MIT
const { isUtf8 } = require('node:buffer');
const childProcess = require('node:child_process');
const { win32 } = require('node:path');

const STOCK_CSOUND_FILENAME_LIMIT = 511;

// Win32 contracts used by this original adapter:
// https://learn.microsoft.com/windows/win32/api/winnls/nf-winnls-getacp
// https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-getshortpathnamew
// https://learn.microsoft.com/windows/win32/api/winbase/ns-winbase-file_id_info
// https://learn.microsoft.com/windows/win32/api/minwinbase/ne-minwinbase-file_info_by_handle_class
// https://learn.microsoft.com/dotnet/api/system.text.encoding.getencoding
const encoder = String.raw`
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

public static class BlueAudioPath {
    [DllImport("kernel32.dll")]
    private static extern uint GetACP();

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    private static extern uint GetShortPathNameW(string input, StringBuilder output, uint size);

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

    private static string Encode(string path, int limit, Encoding encoding) {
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

    private static string ShortName(string path) {
        uint required = GetShortPathNameW(path, null, 0);
        if (required == 0) return null;
        var buffer = new StringBuilder((int)required);
        uint written = GetShortPathNameW(path, buffer, required);
        return written != 0 && written < required ? buffer.ToString() : null;
    }

    private static bool SameFile(string original, string alias) {
        const int fileIdInfo = 18;
        const FileShare share = FileShare.ReadWrite | FileShare.Delete;
        uint size = (uint)Marshal.SizeOf(typeof(FileIdentity));
        try {
            using (var source = File.Open(original, FileMode.Open, FileAccess.Read, share))
            using (var candidate = File.Open(alias, FileMode.Open, FileAccess.Read, share)) {
                FileIdentity left, right;
                return GetFileInformationByHandleEx(source.SafeFileHandle, fileIdInfo, out left, size)
                    && GetFileInformationByHandleEx(candidate.SafeFileHandle, fileIdInfo, out right, size)
                    && left.Volume == right.Volume && left.Low == right.Low && left.High == right.High;
            }
        } catch (IOException) {
            return false;
        } catch (UnauthorizedAccessException) {
            return false;
        } catch (ArgumentException) {
            return false;
        } catch (NotSupportedException) {
            return false;
        }
    }

    public static string Resolve(string path, int limit, Encoding encoding) {
        string direct = Encode(path, limit, encoding);
        if (direct != null) return direct;
        string alias = ShortName(path);
        if (alias == null) return "-";
        string encodedAlias = Encode(alias, limit, encoding);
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
    [Console]::WriteLine([BlueAudioPath]::Resolve($path, $request.byteLimit, $encoding))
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
  const unresolved = [];
  for (const path of new Set(paths)) {
    result.set(path, null);
    if (!validLimit || path.includes('\0') || !path.isWellFormed()) continue;
    const normalized = path.replaceAll('\\', '/');
    const { root } = win32.parse(normalized);
    if (!root || root === '/' || normalized.startsWith('//?/') || normalized.startsWith('//./'))
      continue;
    if (!win32.isAbsolute(normalized)) continue;
    const byteLength = Buffer.byteLength(normalized, 'utf8');
    if (byteLength <= byteLimit && (utf8 || byteLength === normalized.length)) {
      result.set(path, Array.from(Buffer.from(normalized, 'utf8')));
    } else {
      unresolved.push(path);
    }
  }
  if (!unresolved.length) return result;

  const { SystemRoot } = process.env;
  const powershell = SystemRoot
    ? win32.join(SystemRoot, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe')
    : 'powershell.exe';
  const encodedCommand = Buffer.from(encoder, 'utf16le').toString('base64');
  const { error, status, stdout, stderr } = childProcess.spawnSync(
    powershell,
    ['-NoLogo', '-NoProfile', '-NonInteractive', '-EncodedCommand', encodedCommand],
    {
      input: JSON.stringify({ paths: unresolved, byteLimit, ...(utf8 && { utf8 }) }),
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
  if (rows.length !== unresolved.length) {
    throw new Error(`PowerShell returned the wrong number of ${filename}s.`);
  }
  for (const [index, row] of rows.entries()) {
    if (row === '-') continue;
    const bytes = Buffer.from(row, 'base64');
    if (
      !bytes.length ||
      bytes.length > byteLimit ||
      bytes.includes(0) ||
      bytes.includes(0x5c) ||
      (utf8 && !isUtf8(bytes)) ||
      bytes.toString('base64') !== row
    ) {
      throw new Error(`PowerShell returned an invalid ${filename}.`);
    }
    result.set(unresolved[index], Array.from(bytes));
  }
  return result;
}

module.exports = {
  STOCK_CSOUND_FILENAME_LIMIT,
  resolveStockWindowsAudioPaths,
  resolveWindowsUtf8AudioPaths,
};
