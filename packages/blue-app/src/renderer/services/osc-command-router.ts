import { findOscCommandById, type OscCommandEvent } from '../../shared/osc-control';

export interface OscProjectActions {
  loaded: boolean;
  flushPendingPatches(): Promise<void>;
  rewindToStart(): void;
  navigateToNextMarker(): void;
  navigateToPreviousMarker(): void;
}

export interface OscPlaybackActions {
  playAfterEdits(action: 'fresh'): Promise<void>;
  stop(): Promise<void>;
}

export interface OscBlueLiveState {
  running: boolean;
}

export interface OscBlueLiveApi {
  toggleProjectAudio(): Promise<unknown>;
  sendBlueLiveAllNotesOff(): Promise<unknown>;
}

export interface OscCommandRouterDeps {
  getProject: () => OscProjectActions;
  getPlayback: () => OscPlaybackActions;
  getBlueLive: () => OscBlueLiveState;
  blueLiveApi: OscBlueLiveApi;
  onError?: (error: unknown, event: OscCommandEvent) => void;
}

/**
 * A single primary-renderer command queue. Socket delivery is synchronous and
 * UDP can burst messages, so preserving the queue prevents a later play from
 * seeing an uncommitted rewind/marker patch or two lifecycle calls from
 * creating concurrent engine operations.
 */
export class OscCommandRouter {
  private queue: Promise<void> = Promise.resolve();
  private stopSequence = 0;
  private activePlay?: { stopping?: Promise<void> };

  constructor(private readonly deps: OscCommandRouterDeps) {}

  dispatch(event: OscCommandEvent): Promise<void> {
    const report = (error: unknown) => this.deps.onError?.(error, event);
    if (event.commandId === 'score.stop') {
      ++this.stopSequence;
      // Stop must reach the store while Play waits for edits or an engine.
      // Subsequent commands still wait for both operations to settle.
      if (this.activePlay && !this.activePlay.stopping) {
        this.activePlay.stopping = this.execute(event).catch(report);
        return this.activePlay.stopping;
      }
    }
    const sequence = this.stopSequence;
    this.queue = this.queue
      .then(async () => {
        if (event.commandId !== 'score.play') return this.execute(event);
        if (sequence !== this.stopSequence) return;
        const play: { stopping?: Promise<void> } = {};
        this.activePlay = play;
        try {
          await this.execute(event);
        } finally {
          this.activePlay = undefined;
          await play.stopping;
        }
      })
      .catch(report);
    return this.queue;
  }

  private async execute(event: OscCommandEvent): Promise<void> {
    const command = findOscCommandById(event.commandId);
    if (!command) return;

    const blueLive = this.deps.getBlueLive();
    await command.execute({
      project: this.deps.getProject(),
      playback: this.deps.getPlayback(),
      blueLive: {
        running: blueLive.running,
        toggleProjectAudio: () => this.deps.blueLiveApi.toggleProjectAudio(),
        allNotesOff: () => this.deps.blueLiveApi.sendBlueLiveAllNotesOff(),
      },
    });
  }
}
