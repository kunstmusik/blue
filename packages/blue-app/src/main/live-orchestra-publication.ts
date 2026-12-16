import { setTimeout as delay } from 'node:timers/promises';
import type {
  OrchestraRevisionRequest,
  OrchestraRevisionReceipt,
  OrchestraRevisionFence,
  OrchestraRevisionOperation,
  RuntimeScoreOwner,
} from '@blue/engine-client';

export interface OrchestraTransport {
  owner: RuntimeScoreOwner;
  send(
    request: OrchestraRevisionRequest,
    canSend?: () => boolean,
  ): Promise<OrchestraRevisionReceipt>;
}

export type OrchestraInitializationFailure = NonNullable<
  OrchestraRevisionReceipt['initializationFailure']
>;

const WAITING_FOR_SOURCE_RELEASE =
  'Waiting for sounding notes to release before replacing this source.';
const SOURCE_RELEASE_RETRY_MS = 12;
const SOURCE_RELEASE_WAIT_LIMIT_MS = 250;

export class OrchestraFailure extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

/** One writer per shared session. Prepare and publish use different queue-time fences.
 * Lost acknowledgements are inspected using the original token, never recompiled blindly. */
export class OrchestraPublication {
  private serial = 0n;
  private applied = 0n;
  private initializationAfter = 0n;
  constructor(
    private readonly transport: OrchestraTransport,
    private readonly observeInitializationFailure?: (
      failure: OrchestraInitializationFailure,
    ) => boolean,
  ) {}

  async observeStatus(current: () => boolean) {
    // A structural-capable host retains up to one initialization failure for
    // each compiled definition. Drain in receipt order before using its base.
    for (let checked = 0; checked <= 1024 && current(); checked++) {
      const status = await this.transport.send({
        kind: 'status',
        ...this.transport.owner,
        ...(this.observeInitializationFailure && { initializationAfter: this.initializationAfter }),
      });
      if (!current()) return;
      if (status.outcome !== 'ready' && status.outcome !== 'unchanged')
        throw new OrchestraFailure(
          status.outcome,
          status.detail || 'The current audio session is unavailable.',
        );
      const failure = status.initializationFailure;
      if (failure && this.observeInitializationFailure) {
        if (failure.sequence !== this.initializationAfter + 1n)
          throw new OrchestraFailure(
            'gap',
            'An audio initialization failure could not be confirmed.',
          );
        const rolledBack = this.observeInitializationFailure(failure);
        if (rolledBack) this.applied++;
        this.initializationAfter = failure.sequence;
        continue;
      }
      if (status.appliedRevision !== this.applied)
        throw new OrchestraFailure('gap', 'The current audio version is unknown. Reopen audio.');
      return status;
    }
    if (current())
      throw new OrchestraFailure(
        'gap',
        'The engine exceeded its audio initialization result limit.',
      );
  }

  async install(target: number, definition: bigint, source: string, current: () => boolean) {
    const key = BigInt(target);
    return await this.publish({ target, ownerKey: key, route: key, definition, source }, current);
  }

  async installOperations(
    operations: readonly OrchestraRevisionOperation[],
    current: () => boolean,
  ) {
    return await this.publish({ operations }, current);
  }

  private async publish(
    preparation:
      | Omit<
          Extract<OrchestraRevisionRequest, { kind: 'prepare'; target: number }>,
          'kind' | keyof OrchestraRevisionFence
        >
      | { operations: readonly OrchestraRevisionOperation[] },
    current: () => boolean,
  ) {
    let staleRetries = 0;
    let releaseDeadline: number | undefined;
    while (current()) {
      const status = await this.observeStatus(current);
      if (!status || !current()) return;
      const requestId = ++this.serial;
      const fence = {
        ...this.transport.owner,
        requestId,
        baseRevision: this.applied,
        desiredRevision: this.applied + 1n,
        scoreRevision: status.scoreRevision,
        mixerRevision: status.mixerRevision,
      };
      const receipt = await this.submit(fence, preparation, current);
      if (receipt.outcome === 'applied') {
        this.applied = receipt.appliedRevision;
        return receipt;
      }
      if (receipt.outcome === 'stale') {
        if (receipt.detail === WAITING_FOR_SOURCE_RELEASE) {
          releaseDeadline ??= performance.now() + SOURCE_RELEASE_WAIT_LIMIT_MS;
          const remaining = releaseDeadline - performance.now();
          if (remaining > 0) {
            await delay(Math.min(SOURCE_RELEASE_RETRY_MS, remaining));
            continue;
          }
        } else if (staleRetries++ < 2) {
          await delay(10);
          continue;
        }
      }
      if (!current()) return;
      throw new OrchestraFailure(
        receipt.outcome,
        receipt.detail || 'Orchestra change failed (' + receipt.outcome + ').',
      );
    }
  }

  private async submit(
    fence: OrchestraRevisionFence,
    preparation: Parameters<OrchestraPublication['publish']>[0],
    current: () => boolean,
  ) {
    const end = Date.now() + 10000;
    let request: OrchestraRevisionRequest = {
      kind: 'prepare',
      ...fence,
      ...preparation,
    };
    let cancelling = false;
    let failures = 0;
    for (;;) {
      let result: OrchestraRevisionReceipt;
      try {
        result = await this.transport.send(
          request,
          request.kind === 'prepare' || request.kind === 'publish' ? current : undefined,
        );
        failures = 0;
      } catch (error) {
        // A local refusal to encode/send PREPARE cannot have reserved a
        // native candidate. Keep the original diagnostic.
        if (error instanceof OrchestraFailure && request.kind === 'prepare') throw error;
        if (++failures > 3)
          throw new OrchestraFailure(
            'gap',
            'Could not confirm the audio change. Reopen audio. ' + String(error),
          );
        request = { kind: current() ? 'inspect' : 'cancel', ...fence };
        await delay(10);
        continue;
      }
      if (!['pending', 'submitted', 'ready'].includes(result.outcome)) return result;
      if (Date.now() > end + 2000)
        throw new OrchestraFailure(
          'gap',
          'Blue Engine could not confirm cancellation. Reopen audio.',
        );
      if (!cancelling && (!current() || Date.now() > end)) {
        cancelling = true;
        request = { kind: 'cancel', ...fence };
      } else if (!cancelling && result.outcome === 'ready') {
        request = { kind: 'publish', ...fence };
      } else {
        await delay(5);
        request = { kind: 'inspect', ...fence };
      }
    }
  }
}
