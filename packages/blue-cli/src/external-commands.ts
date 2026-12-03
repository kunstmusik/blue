import type { ExternalCommandExecutor } from '@blue/data';
import { formatExternalExecutionError, runExternalScoreCommand } from '@blue/score-host';

/** Each compilation owns its command failures, including errors caught by External. */
export class CliExternalCommands implements ExternalCommandExecutor {
  failure: Error | undefined;

  constructor(private readonly projectDirectory: string) {}

  execute(commandLine: string, text: string): string {
    try {
      return runExternalScoreCommand(commandLine, text, this.projectDirectory);
    } catch (error) {
      this.failure = new Error(
        'External score generation failed: ' + formatExternalExecutionError(error),
      );
      throw this.failure;
    }
  }
}
