import { capability, curveKeyPair, type Request, type Subscriber } from 'zeromq';

/** One managed launch. Private fields keep key material out of options and diagnostics. */
export class EngineCurve {
  readonly #serverKey: string;
  readonly #client: ReturnType<typeof curveKeyPair>;
  #bootstrap?: Buffer;

  constructor() {
    if (!capability.curve) throw new Error('Blue Engine TCP requires ZeroMQ CURVE support.');
    const server = curveKeyPair();
    this.#client = curveKeyPair();
    this.#serverKey = server.publicKey;
    // --curve-stdin-v1: two Z85 keys, no delimiter or trailing newline.
    this.#bootstrap = Buffer.from(server.secretKey + this.#client.publicKey, 'ascii');
  }

  takeBootstrap(): Buffer {
    const bytes = this.#bootstrap;
    if (!bytes) throw new Error('Blue Engine TCP credentials already delivered.');
    this.#bootstrap = undefined;
    return bytes;
  }

  configure(socket: Request | Subscriber): void {
    try {
      socket.curveServerKey = this.#serverKey;
      socket.curvePublicKey = this.#client.publicKey;
      socket.curveSecretKey = this.#client.secretKey;
      if (socket.securityMechanism === 'curve') return;
    } catch {
      // Do not surface native option errors containing a rejected value.
    }
    throw new Error('Could not secure the Blue Engine TCP connection with CURVE.');
  }
}
