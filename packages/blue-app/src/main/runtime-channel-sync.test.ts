import { expect, it, vi } from 'vite-plus/test';
import { syncRuntimeChannel } from './runtime-channel-sync';

it.each([true, false])(
  'writes once to the project session and preserves acknowledgement %s',
  async (ok) => {
    const reply = { ok, message: ok ? '' : 'Channel not available' };
    const write = vi.fn(async () => reply);
    expect(await syncRuntimeChannel(write, 'gain', 0.2)).toEqual(reply);
    expect(write.mock.calls).toEqual([['gain', 0.2]]);
  },
);
it('reports transport failure without retrying on a different host', async () => {
  const write = vi.fn().mockRejectedValue(new Error('disconnected'));
  expect(await syncRuntimeChannel(write, 'gain', 0.2)).toEqual({
    ok: false,
    message: 'disconnected',
  });
  expect(write).toHaveBeenCalledOnce();
});
