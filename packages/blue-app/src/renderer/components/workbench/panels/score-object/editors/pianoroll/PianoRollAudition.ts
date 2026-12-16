import type {
  PianoRollAuditionRequest,
  ProjectInputOutcome,
} from '../../../../../../../shared/project-performance';
import type { PianoRollPitch } from './types';

type Owner = 'canvas' | 'header';
type Fence = Pick<PianoRollAuditionRequest, 'sessionId' | 'documentRevision' | 'inputEpoch'> & {
  projectSessionId?: number;
};
type Target = Pick<PianoRollAuditionRequest, 'target' | 'libraryEditorSessionId'>;

interface AuditionCallbacks {
  audioFence: () => Fence | null;
  target: () => Target;
  send: (request: PianoRollAuditionRequest) => Promise<ProjectInputOutcome>;
  report: (message: string | null) => void;
  prepare?: () => Promise<unknown> | undefined;
  gestureId?: () => string;
}

interface ActiveAudition {
  readonly owner: Owner;
  readonly id: string;
  readonly initialFence: Fence;
  readonly target: Target;
  readonly noteIndex?: number;
  readonly companionIndices?: readonly number[];
  pitch: PianoRollPitch;
  sent?: PianoRollAuditionRequest;
}

/**
 * One transient gesture per editor. Admission captures the ready audio session.
 * Companion indices stay fixed for the lifetime of the gesture. During preparation
 * the latest pitch wins. Each subsequent pitch supersedes
 * older native work by sequence. End revokes the local owner synchronously and
 * releases through the original fence, even if a start is still pending.
 */
export class PianoRollAudition {
  private active?: ActiveAudition;

  constructor(private readonly callbacks: AuditionCallbacks) {}

  begin(
    owner: Owner,
    pitch: PianoRollPitch,
    noteIndex?: number,
    companionIndices?: readonly number[],
  ): boolean {
    this.end();
    this.callbacks.report(null);
    const initialFence = this.callbacks.audioFence();
    if (!initialFence) return false;
    const active = {
      owner,
      id: this.callbacks.gestureId?.() ?? crypto.randomUUID(),
      initialFence,
      target: this.callbacks.target(),
      noteIndex,
      companionIndices: companionIndices?.length ? [...companionIndices] : undefined,
      pitch,
    };
    this.active = active;
    const ready = () => {
      this.cancelIfInvalid();
      const fence = this.callbacks.audioFence();
      if (this.active === active && fence) this.send(active, fence);
    };
    try {
      const prepared = this.callbacks.prepare?.();
      if (prepared) void prepared.then(ready, (error: unknown) => this.fail(active, error));
      else ready();
    } catch (error) {
      this.fail(active, error);
    }
    return this.active === active;
  }

  replace(owner: Owner, pitch: PianoRollPitch): void {
    this.cancelIfInvalid();
    const active = this.active;
    if (
      active?.owner !== owner ||
      (active.pitch.octave === pitch.octave && active.pitch.scaleDegree === pitch.scaleDegree)
    ) {
      return;
    }
    active.pitch = pitch;
    if (active.sent) this.send(active, active.sent);
  }

  cancelIfInvalid(): void {
    const active = this.active;
    if (!active) return;
    const fence = this.callbacks.audioFence();
    if (
      !fence ||
      fence.sessionId !== active.initialFence.sessionId ||
      fence.inputEpoch !== active.initialFence.inputEpoch ||
      fence.projectSessionId !== active.initialFence.projectSessionId ||
      (active.sent && fence.documentRevision !== active.sent.documentRevision)
    ) {
      this.end();
    }
  }

  end(owner?: Owner): void {
    const active = this.active;
    if (!active || (owner && owner !== active.owner)) return;
    this.active = undefined;
    if (active.sent) {
      const { companionIndices: _companions, ...sent } = active.sent;
      void this.deliver({ ...sent, type: 'end', sequence: sent.sequence + 1 }).catch(() => {});
    }
  }

  private send(active: ActiveAudition, fence: Fence): void {
    const request: PianoRollAuditionRequest = {
      sessionId: fence.sessionId,
      documentRevision: fence.documentRevision,
      inputEpoch: fence.inputEpoch,
      ...active.target,
      octave: active.pitch.octave,
      scaleDegree: active.pitch.scaleDegree,
      noteIndex: active.noteIndex,
      ...(active.companionIndices && { companionIndices: active.companionIndices }),
      gestureId: active.id,
      type: active.sent ? 'replace' : 'begin',
      sequence: (active.sent?.sequence ?? 0) + 1,
    };
    active.sent = request;
    void this.deliver(request).then(
      (result) => {
        if (!result.ok && active.sent === request) this.fail(active, result.message);
      },
      (error: unknown) => {
        if (active.sent === request) this.fail(active, error);
      },
    );
  }

  private async deliver(request: PianoRollAuditionRequest): Promise<ProjectInputOutcome> {
    return this.callbacks.send(request);
  }

  private fail(active: ActiveAudition, reason: unknown): void {
    if (this.active !== active) return;
    this.end();
    this.callbacks.report(
      (reason instanceof Error ? reason.message : typeof reason === 'string' ? reason : '') ||
        'Piano Roll preview is unavailable.',
    );
  }
}
