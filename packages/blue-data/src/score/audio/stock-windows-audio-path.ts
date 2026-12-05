import type { CompileData } from '../../compile-data';

const stockWindowsFilenameOpcode = `opcode BlueAudioClipSourcePath, S, Si[]
  SOriginal, iBytes[] xin
  SPlatform getcfg 6
  iWindows strcmp SPlatform, "Win32"
  SSelected strcpy SOriginal
  if iWindows == 0 then
    SSelected strcpy ""
    iIndex = 0
    while iIndex < lenarray(iBytes) do
      SPart sprintf "%c", iBytes[iIndex]
      SSelected strcat SSelected, SPart
      iIndex += 1
    od
  endif
  xout SSelected
endop
`;

export function stockAudioFilenameExpression(
  compileData: CompileData,
  original: string,
  windowsBytes: readonly number[] | undefined,
): string {
  if (!windowsBytes?.length) return original;
  if (
    windowsBytes.length > 1023 ||
    windowsBytes.some((value) => !Number.isInteger(value) || value < 1 || value > 255)
  )
    throw new Error('Invalid Windows audio filename bytes.');

  const key = JSON.stringify(['stock-windows-audio-path', original, windowsBytes]);
  const existing = compileData.getCompilationVariable(key);
  if (typeof existing === 'string') return existing;

  if (!compileData.getCompilationVariable(stockWindowsFilenameOpcode)) {
    compileData.appendGlobalOrc(stockWindowsFilenameOpcode);
    compileData.setCompilationVariable(stockWindowsFilenameOpcode, true);
  }
  const index = Number(compileData.getCompilationVariable('stock-windows-audio-path-count') ?? 0);
  compileData.setCompilationVariable('stock-windows-audio-path-count', index + 1);
  const selected = `gSBlueClipFilename${index}`;
  const bytes = `giBlueClipFilenameBytes${index}`;
  compileData.appendGlobalOrc(`${bytes}[] fillarray ${windowsBytes.join(',')}
${selected} BlueAudioClipSourcePath ${original}, ${bytes}
`);
  compileData.setCompilationVariable(key, selected);
  return selected;
}
