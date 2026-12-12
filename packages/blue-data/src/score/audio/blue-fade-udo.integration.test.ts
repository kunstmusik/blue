import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { expect, it } from 'vite-plus/test';
import { BLUE_FADE_UDO } from './blue-fade-udo';

const hasCsound = spawnSync('csound', ['--version'], { stdio: 'ignore' }).status === 0;

it.skipIf(!hasCsound)(
  'enters a file fade with the gain an uninterrupted clip has at that beat',
  () => {
    const directory = mkdtempSync(path.join(tmpdir(), 'blue-clip-fade-'));
    const csd = path.join(directory, 'entry.csd');
    // Check all five curves at one point in the fade-in and two points in the fade-out.
    const notes = [0, 1, 2, 3, 4].flatMap((shape) =>
      [0.015625, 0.078125, 0.109375].map((offset) => `i1 0 0.125 ${shape} ${offset}`),
    );
    try {
      writeFileSync(
        csd,
        `<CsoundSynthesizer>
<CsOptions>
-n -d -m0
</CsOptions>
<CsInstruments>
sr = 8192
ksmps = 8
nchnls = 1
0dbfs = 1
${BLUE_FADE_UDO}
instr 1
  aFull, aInvFull blue_fade 0, .125, .0625, p4, .0625, p4
  aEntry, aInvEntry blue_fade p5, .125, .0625, p4, .0625, p4
  kFull downsamp aFull
  kEntry downsamp aEntry
  kBlock timeinstk
  kFirst init 0
  if kBlock == 1 then
    kFirst = kEntry
  endif
  printf "ENTRY_GAIN %d %.6f %.8f %.8f\\n", (kBlock == 1 + p5 * kr ? 1 : 0), p4, p5, kFull, kFirst
endin
</CsInstruments>
<CsScore>
${notes.join('\n')}
</CsScore>
</CsoundSynthesizer>`,
      );
      const run = spawnSync('csound', [csd], { encoding: 'utf8' });
      const output = run.stdout + run.stderr;
      expect(run.status, output).toBe(0);
      const gains = [...output.matchAll(/ENTRY_GAIN (\d+) ([\d.]+) ([\d.e+-]+) ([\d.e+-]+)/g)];
      expect(gains).toHaveLength(notes.length);
      for (const [, shape, offset, full, entered] of gains) {
        expect(Number(entered), `curve ${shape}, offset ${offset}`).toBeCloseTo(Number(full), 5);
      }
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  },
);
