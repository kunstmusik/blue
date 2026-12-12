import { setTimeout as delay } from 'node:timers/promises';
import type {
  OrchestraRevisionRequest,
  OrchestraRevisionReceipt,
  OrchestraRevisionFence,
  RuntimeScoreOwner,
} from '@blue/engine-client';

export interface OrchestraTransport {
  owner: RuntimeScoreOwner;
  send(
    request: OrchestraRevisionRequest,
    canSend?: () => boolean,
  ): Promise<OrchestraRevisionReceipt>;
}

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
  constructor(private readonly transport: OrchestraTransport) {}

  async install(target: number, definition: bigint, source: string, current: () => boolean) {
    for (let retry = 0; retry < 3 && current(); retry++) {
      const status = await this.transport.send({ kind: 'status', ...this.transport.owner });
      if (!current()) return;
      if (status.outcome !== 'ready' && status.outcome !== 'unchanged')
        throw new OrchestraFailure(
          status.outcome,
          status.detail || 'The current audio session is unavailable.',
        );
      if (status.appliedRevision !== this.applied)
        throw new OrchestraFailure('gap', 'The current audio version is unknown. Reopen audio.');
      const requestId = ++this.serial;
      const fence = {
        ...this.transport.owner,
        requestId,
        baseRevision: this.applied,
        desiredRevision: this.applied + 1n,
        scoreRevision: status.scoreRevision,
        mixerRevision: status.mixerRevision,
      };
      const receipt = await this.submit(fence, target, definition, source, current);
      if (receipt.outcome === 'applied') {
        this.applied = receipt.appliedRevision;
        return receipt;
      }
      if (receipt.outcome === 'stale' && retry < 2) {
        await delay(10);
        continue;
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
    target: number,
    definition: bigint,
    source: string,
    current: () => boolean,
  ) {
    const key = BigInt(target);
    const end = Date.now() + 10000;
    let request: OrchestraRevisionRequest = {
      kind: 'prepare',
      ...fence,
      ownerKey: key,
      route: key,
      target,
      definition,
      source,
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
