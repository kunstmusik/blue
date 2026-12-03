import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { inspectSoundFont, parseSoundFontOutput } from './soundfont-viewer';

const temporaryDirectories: string[] = [];

afterEach(() => {
  for (const directory of temporaryDirectories.splice(0)) {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});

describe('SoundFont Viewer Csound utility', () => {
  it('parses Csound instrument and preset sections', () => {
    const parsed = parseSoundFontOutput(`
Instrument list of "piano.sf2"
  0) Piano 1
 12) Warm Pad
Preset list of "piano.sf2"
  0) Piano 1             prog:0   bank:0
  1) Warm Pad            prog:89  bank:3
`);

    expect(parsed).toEqual({
      instruments: [
        { number: 0, name: 'Piano 1' },
        { number: 12, name: 'Warm Pad' },
      ],
      presets: [
        { number: 0, name: 'Piano 1', presetNumber: 0, bank: 0 },
        { number: 1, name: 'Warm Pad', presetNumber: 89, bank: 3 },
      ],
    });
  });

  it.each(['\n', '\r', '\0'])('rejects a SoundFont path containing %j', async (character) => {
    const runCsound = vi.fn();
    await expect(inspectSoundFont('Piano' + character + 'Bass.sf2', { runCsound })).rejects.toThrow(
      /path/i,
    );
    expect(runCsound).not.toHaveBeenCalled();
  });

  it('runs through the injected Csound seam and removes the temporary probe', async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-soundfont-probe-test-'));
    temporaryDirectories.push(root);
    const filePath = path.join(root, 'Piano $Take$$.sf2');
    fs.writeFileSync(filePath, 'not a real soundfont');
    const runCsound = vi.fn(async (args: string[], cwd: string) => {
      expect(args.slice(0, 2)).toEqual(['-n', `--strset1=${filePath}`]);
      expect(cwd).toMatch(/blue-soundfont-/u);
      const csd = fs.readFileSync(args[2]!, 'utf-8');
      expect(csd).toContain('gS_fontPath strget 1');
      expect(csd).toContain('sfload gS_fontPath');
      expect(csd).not.toContain(filePath);
      return {
        exitCode: 0,
        stdout:
          'Instrument list of "test.sf2"\n  0) Piano\nPreset list of "test.sf2"\n  0) Piano prog:0 bank:0\n',
        stderr: '',
      };
    });

    await expect(inspectSoundFont(filePath, { runCsound }, root)).resolves.toEqual({
      filePath,
      instruments: [{ number: 0, name: 'Piano' }],
      presets: [{ number: 0, name: 'Piano', presetNumber: 0, bank: 0 }],
    });
    expect(runCsound).toHaveBeenCalledWith(
      expect.any(Array),
      expect.stringContaining('blue-soundfont-'),
    );
    expect(fs.readdirSync(root)).toEqual(['Piano $Take$$.sf2']);
  });
});
