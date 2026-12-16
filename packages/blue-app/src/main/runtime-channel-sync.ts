/** One project performance receives each channel write, including Live-only input. */
export async function syncRuntimeChannel(
  setChannel: (name: string, value: number) => Promise<{ ok: boolean; message: string }>,
  name: string,
  value: number,
): Promise<{ ok: boolean; message: string }> {
  try {
    return await setChannel(name, value);
  } catch (error) {
    return { ok: false, message: error instanceof Error ? error.message : String(error) };
  }
}
