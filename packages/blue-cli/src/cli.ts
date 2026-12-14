import fs from 'node:fs/promises';
import { statSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { Command } from 'commander';
import {
  readProjectXml,
  XmlLoadError,
  initializeJavaScriptRuntime,
  JavaScriptSession,
  getExternalCommandExecutor,
  setExternalCommandExecutor,
} from '@blue/data';
import { startCliJavaRuntime } from './java-runtime';
import { resolveCliTuningScales } from './tuning-scales';
import { prepareCliAudioLayout } from './audio-layout';
import { CliExternalCommands } from './external-commands';

export type CompileMode = 'disk' | 'realtime' | 'bluelive';

interface CompileCommandOptions {
  project: string;
  output: string;
  realtime?: boolean;
  bluelive?: boolean;
}

interface CompileProjectRequest {
  projectPath: string;
  outputPath: string;
  mode: CompileMode;
}

export function resolveCompileMode(
  options: Pick<CompileCommandOptions, 'realtime' | 'bluelive'>,
): CompileMode {
  if (options.realtime && options.bluelive) {
    throw new Error('`--realtime` and `--bluelive` are mutually exclusive.');
  }

  if (options.bluelive) {
    return 'bluelive';
  }

  if (options.realtime) {
    return 'realtime';
  }

  return 'disk';
}

function isSameFile(source: string, destination: string): boolean {
  try {
    // Adjacent Windows file IDs can round to the same JavaScript number.
    const input = statSync(source, { bigint: true });
    const output = statSync(destination, { bigint: true });
    return input.dev === output.dev && input.ino === output.ino;
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return false;
    throw error;
  }
}

// The data runtime has one external executor per process.
let compilationQueue: Promise<unknown> = Promise.resolve();

export function compileProject(request: CompileProjectRequest): Promise<{ bytesWritten: number }> {
  const compilation = compilationQueue.then(() => compileProjectNow(request));
  compilationQueue = compilation.catch(() => undefined);
  return compilation;
}

async function compileProjectNow(
  request: CompileProjectRequest,
): Promise<{ bytesWritten: number }> {
  const projectPath = path.resolve(request.projectPath);
  const outputPath = path.resolve(request.outputPath);

  if (projectPath === outputPath || isSameFile(projectPath, outputPath)) {
    throw new Error('Output must be a different file from the source project.');
  }

  const source = await fs.readFile(projectPath, 'utf8');
  const report = readProjectXml(source, {
    kind: 'project',
    label: projectPath,
    nativePath: projectPath,
  });
  for (const diagnostic of report.diagnostics) {
    const value =
      diagnostic.value === undefined ? '' : ` Value: ${JSON.stringify(diagnostic.value)}.`;
    process.stderr.write(
      `[${diagnostic.severity} ${diagnostic.code}] ${diagnostic.source.label}: ${diagnostic.path}: ${diagnostic.message}${value} ${diagnostic.recovery}\n`,
    );
  }
  if (!report.ok) throw new XmlLoadError(report.diagnostics);
  const project = report.value;
  if (request.mode !== 'bluelive') resolveCliTuningScales(project);
  await initializeJavaScriptRuntime();
  const commands = new CliExternalCommands(path.dirname(projectPath));
  const previousExecutor = getExternalCommandExecutor();
  const session = new JavaScriptSession();
  setExternalCommandExecutor(commands);
  let java: Awaited<ReturnType<typeof startCliJavaRuntime>> = null;
  let csd: string;
  try {
    java = await startCliJavaRuntime(project, path.dirname(projectPath));
    await project.processOnLoadAsync(session, java?.client);
    const layout = prepareCliAudioLayout(
      project,
      path.dirname(projectPath),
      request.mode,
      outputPath,
    );
    csd =
      request.mode === 'bluelive'
        ? (await project.toBlueLiveCSDAsync(session, java?.client, false, layout)).csdText
        : request.mode === 'realtime'
          ? await project.toCSDAsync(session, java?.client, layout)
          : await project.toDiskCSDAsync(session, java?.client, layout);
    if (commands.failure) throw commands.failure;
  } finally {
    setExternalCommandExecutor(previousExecutor);
    try {
      session.dispose();
    } finally {
      await java?.dispose();
    }
  }

  await fs.mkdir(path.dirname(outputPath), { recursive: true });
  await fs.writeFile(outputPath, csd, 'utf8');

  return { bytesWritten: Buffer.byteLength(csd, 'utf8') };
}

function createProgram(): Command {
  const program = new Command();

  program
    .name('blue-cli')
    .description('Compile Blue .blue projects into Csound .csd files.')
    .showHelpAfterError();

  program
    .command('compile')
    .description('Compile a Blue project to a Csound CSD file.')
    .requiredOption('-p, --project <path>', 'input .blue project file')
    .requiredOption('-o, --output <path>', 'output .csd file')
    .option('--realtime', 'generate the CSD used for realtime playback')
    .option('--bluelive', 'generate the CSD used for Blue Live playback')
    .action(async (options: CompileCommandOptions) => {
      const mode = resolveCompileMode(options);
      const { bytesWritten } = await compileProject({
        projectPath: options.project,
        outputPath: options.output,
        mode,
      });

      process.stdout.write(
        `Wrote ${path.resolve(options.output)} (${mode}, ${bytesWritten} bytes)\n`,
      );
    });

  return program;
}

export async function main(argv: string[] = process.argv): Promise<void> {
  await createProgram().parseAsync(argv);
}

if (require.main === module) {
  void main().catch((error: unknown) => {
    if (!(error instanceof XmlLoadError))
      process.stderr.write(`${error instanceof Error ? error.message : String(error)}\n`);
    process.exitCode = 1;
  });
}
