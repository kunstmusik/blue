/**
 * Whether a single Csound Score statement defines a numbered function table at time zero.
 * Shared playback leaves these declarations in the startup CSD. Csound validates the
 * table length, GEN routine and its arguments. Later changes and deletions would follow
 * device time while the musical clock can be parked or looping.
 * @param statement - Trimmed Score line without the trailing semicolon comment.
 */
export function isStartupFunctionTable(statement: string): boolean {
  return (
    /^f[ \t]*0*[1-9]\d*[ \t]+[+\-]?(?:0+\.?0*|\.0+)(?:[eE][+\-]?\d+)?[ \t]+\S/.test(statement) &&
    !/[#$\\\r\n]/.test(statement)
  );
}
