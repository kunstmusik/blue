import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vite-plus/test';
import {
  BlueData,
  Machine,
  ObjectBuilder,
  PythonInstrument,
  PythonProcessor,
  SoundLayer,
  TimeDuration,
} from '@blue/data';

const execFileAsync = promisify(execFile);
const distBinaryPath = path.resolve(
  fileURLToPath(new URL('../dist/blue-cli.cjs', import.meta.url)),
);

describe('blue-cli binary smoke test', () => {
  it('compiles Audio with inactive Python and preserves output when Score needs Java', async () => {
    const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-machine-cli-'));
    try {
      const data = new BlueData();
      const machine = new Machine();
      machine.setCode('raise RuntimeError("inactive")');
      machine.getNoteProcessorChain().addProcessor(new PythonProcessor());
      machine.getBlueSynthBuilder().setInstrumentText('out 0');
      (data.getScore()[0]![0]! as SoundLayer).push(machine);
      const projectPath = path.join(tempDir, 'machine.blue');
      const outputPath = path.join(tempDir, 'machine.csd');
      const env = { ...process.env, JAVA_HOME: path.join(tempDir, 'missing-java') };
      fs.writeFileSync(projectPath, data.saveToString());
      await execFileAsync(
        'node',
        [distBinaryPath, 'compile', '-p', projectPath, '-o', outputPath],
        { env },
      );
      const output = fs.readFileSync(outputPath, 'utf8');
      expect(output).toContain('<CsoundSynthesizer>');

      machine.setOutputMode('SCORE');
      fs.writeFileSync(projectPath, data.saveToString());
      await expect(
        execFileAsync('node', [distBinaryPath, 'compile', '-p', projectPath, '-o', outputPath], {
          env,
        }),
      ).rejects.toMatchObject({ code: 1, stderr: expect.stringMatching(/Cannot start Java 17/) });
      expect(fs.readFileSync(outputPath, 'utf8')).toBe(output);
    } finally {
      fs.rmSync(tempDir, { recursive: true, force: true });
    }
  });

  it.each(['disk', 'realtime'])(
    'reports missing Java for %s compilation without replacing output',
    async (mode) => {
      const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-cli-python-'));
      try {
        const data = new BlueData();
        const builder = new ObjectBuilder();
        builder.setLanguageType('PYTHON');
        builder.setCode('score = "i1 0 1"');
        builder.setSubjectiveDuration(TimeDuration.beats(1));
        (data.getScore()[0]![0]! as SoundLayer).push(builder);
        const projectPath = path.join(tempDir, 'project.blue');
        const outputPath = path.join(tempDir, 'project.csd');
        fs.writeFileSync(projectPath, data.saveToString(), 'utf8');
        fs.writeFileSync(outputPath, 'previous output', 'utf8');
        await expect(
          execFileAsync(
            'node',
            [
              distBinaryPath,
              'compile',
              '-p',
              projectPath,
              '-o',
              outputPath,
              ...(mode === 'realtime' ? ['--realtime'] : []),
            ],
            { env: { ...process.env, JAVA_HOME: path.join(tempDir, 'missing-java') } },
          ),
        ).rejects.toMatchObject({
          code: 1,
          stderr: expect.stringMatching(/Cannot start Java 17/),
        });
        expect(fs.readFileSync(outputPath, 'utf8')).toBe('previous output');
      } finally {
        fs.rmSync(tempDir, { recursive: true, force: true });
      }
    },
  );

  it('reports missing Java for enabled Python instruments including Blue Live', async () => {
    const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-cli-runtime-'));
    try {
      const data = new BlueData();
      const projectPath = path.join(tempDir, 'project.blue');
      const outputPath = path.join(tempDir, 'project.csd');
      fs.writeFileSync(projectPath, data.saveToString(), 'utf8');
      await execFileAsync('node', [distBinaryPath, 'compile', '-p', projectPath, '-o', outputPath]);
      expect(fs.readFileSync(outputPath, 'utf8')).toContain('<CsoundSynthesizer>');
      data.getArrangement().addInstrument(new PythonInstrument(), '1');
      fs.writeFileSync(projectPath, data.saveToString(), 'utf8');
      for (const mode of [[], ['--bluelive']]) {
        await expect(
          execFileAsync(
            'node',
            [distBinaryPath, 'compile', '-p', projectPath, '-o', outputPath, ...mode],
            { env: { ...process.env, JAVA_HOME: path.join(tempDir, 'missing-java') } },
          ),
        ).rejects.toMatchObject({
          code: 1,
          stderr: expect.stringMatching(/Cannot start Java 17/),
        });
      }
    } finally {
      fs.rmSync(tempDir, { recursive: true, force: true });
    }
  });

  it('compiles a minimal project through the built binary', async () => {
    const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), 'blue-cli-smoke-'));
    const projectPath = path.join(tempDir, 'project.blue');
    const outputPath = path.join(tempDir, 'project.csd');
    fs.writeFileSync(
      projectPath,
      '<blueData version="5.0.0"><projectProperties/></blueData>',
      'utf8',
    );

    await execFileAsync('node', [distBinaryPath, 'compile', '-p', projectPath, '-o', outputPath]);

    const output = fs.readFileSync(outputPath, 'utf8');

    expect(output).toContain('<CsoundSynthesizer>');
    expect(output).toContain('Generated by blue 2.10.1');
  });
});
