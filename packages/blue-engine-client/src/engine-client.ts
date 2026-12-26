/**
 * EngineClient — ZMQ REQ/REP client for the C++ blue-engine process.
 *
 * Manages connection to a running blue-engine executable and provides
 * methods for all protocol commands plus a pub/sub state stream.
 */
import { isUtf8 } from 'node:buffer';
import { randomBytes } from 'node:crypto';
import { Request, Subscriber } from 'zeromq';
import type { EngineCurve } from './engine-curve';
import {
  encodeSharedDecision,
  encodeSharedStage,
  encodeSharedTransactionRead,
  decodeSharedReceipt,
  decodeSharedTransactionSnapshot,
  type SharedDecision,
  type SharedStage,
  type SharedInputStage,
} from './shared-transaction';
import {
  encodeOrchestraRevision,
  decodeOrchestraRevision,
  type OrchestraRevisionRequest,
  type OrchestraRevisionReply,
} from './orchestra-revision-protocol';
import {
  BLUE_ENGINE_PROTOCOL_VERSION,
  SHARED_MACHINE_AUTOMATION_FEATURE,
  SHARED_PRIVATE_MACHINES_FEATURE,
  SHARED_AUDITION_FEATURE,
  AUTOMATION_DECIMAL_FEATURE,
  BATCH_CHANNELS_FEATURE,
  ORDERED_GATE_WRITE_FEATURE,
  BATCH_AUTOMATIONS_FEATURE,
  MIXER_METERING_FEATURE,
  LIVE_MIXER_INSTRUMENT_FEATURE,
  LIVE_MIXER_FAILURE_FEATURE,
  LIVE_MIXER_CAPACITY_FEATURE,
  LIVE_MIXER_REVISION_FEATURE,
  LIVE_MIXER_ROUTING_FEATURE,
  LIVE_MIXER_ROUTE_AUTOMATION_FEATURE,
  LIVE_ORCHESTRA_FEATURE,
  LIVE_ORCHESTRA_STRUCTURAL_FEATURE,
  RUNTIME_SCORE_FEATURE,
  PROJECT_INPUT_FEATURE,
  PROJECT_EVALUATE_FEATURE,
  RUNTIME_SCORE_CLIPS_FEATURE,
  RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE,
  RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
  RUNTIME_SCORE_WIDE_PFIELDS_FEATURE,
  RUNTIME_SCORE_SHARED_FEATURE,
  RUNTIME_SCORE_SHARED_STOCK_FEATURE,
  RUNTIME_SCORE_SHARED_CLIP_PHASE_FEATURE,
  RUNTIME_SCORE_SHARED_CLEAR_END_FEATURE,
  decodeEngineCapabilitiesJson,
  EngineCapabilities,
  hasEngineFeature,
} from './capabilities';
import {
  decodeProjectPerformanceReceipt,
  decodeProjectPerformanceReceipts,
  encodeProjectEvaluate,
  encodeProjectInputBatch,
  encodeProjectInputPanic,
  encodeProjectInputRead,
  encodeProjectInputRelease,
  type ProjectEvaluate,
  type ProjectInputBatch,
  type ProjectInputRelease,
  type ProjectPerformanceIdentity,
  type ProjectPerformanceReadReply,
  type ProjectPerformanceReply,
} from './project-performance-protocol';
import { decodeMeterFrame, type DecodedMeterFrame } from './meter-codec';
import {
  encodeSetChannel,
  encodeGetChannel,
  encodeCreateAutomation,
  encodeUpdateAutomation,
  encodeBatchCreateAutomations,
  encodeBatchUpdateAutomations,
  decodeBatchAutomationIds,
  encodeNameCommand,
  encodeNoPayloadCommand,
  decodeAutomationList,
  decodeEngineStatePayload,
  AutomationCurveCode,
  AutomationPoint,
  BatchAutomationEntry,
  AutomationListEntry,
  EngineStateSnapshot,
  ENGINE_STATE_TOPIC,
  ENGINE_METERS_TOPIC,
  CMD_CREATE_ENGINE,
  CMD_CREATE_OWNED_ENGINE,
  CMD_COMPILE_ORC,
  CMD_READ_SCORE,
  CMD_SET_OPTION,
  CMD_START,
  CMD_STOP,
  CMD_DESTROY_ENGINE,
  CMD_GET_ENGINE_STATE,
  CMD_GET_CAPABILITIES,
  CMD_RUNTIME_SCORE_STATUS,
  CMD_PROJECT_INPUT_BATCH,
  CMD_PROJECT_INPUT_RELEASE,
  CMD_PROJECT_INPUT_PANIC,
  CMD_PROJECT_INPUT_READ,
  CMD_PROJECT_EVALUATE,
  CMD_RUNTIME_SCORE_CLIPS_STATUS,
  CMD_RUNTIME_SCORE_CLIPS_FEEDBACK,
  CMD_RUNTIME_SCORE_PUBLISH,
  CMD_RUNTIME_SCORE_CONTROL,
  CMD_RUNTIME_SCORE_RETIRE,
  CMD_RUNTIME_SCORE_SHARED_PUBLISH,
  CMD_RUNTIME_SCORE_SHARED_CONTROL,
  CMD_RUNTIME_SCORE_SHARED_READ,
  CMD_CREATE_CHANNEL,
  CMD_SET_CHANNEL,
  CMD_GET_CHANNEL,
  CMD_GET_SHM_NAME,
  CMD_BATCH_SET_CHANNELS,
  CMD_ORDERED_GATE_WRITE,
  CMD_BATCH_GET_CHANNELS,
  encodeSetChannels,
  encodeGetChannels,
  decodeBatchChannelValues,
  BatchChannelEntry,
  CMD_CREATE_AUTOMATION,
  CMD_UPDATE_AUTOMATION,
  CMD_BATCH_CREATE_AUTOMATIONS,
  CMD_BATCH_UPDATE_AUTOMATIONS,
  CMD_DELETE_AUTOMATION,
  CMD_ENABLE_AUTOMATION,
  CMD_DISABLE_AUTOMATION,
  CMD_LIST_AUTOMATION,
  CMD_CLEAR_AUTOMATION,
  ORCHESTRA_COMMAND,
  SHARED_TRANSACTION_COMMAND,
} from './protocol';
import {
  decodeRuntimeScoreResult,
  decodeRuntimeScoreClipsFeedback,
  decodeRuntimeScoreClipsStatus,
  encodeRuntimeScoreClipsFeedback,
  encodeRuntimeScoreClipsStatus,
  decodeRuntimeScoreStatus,
  encodeRuntimeScoreControl,
  encodeRuntimeScorePublish,
  encodeRuntimeScoreSharedPublish,
  encodeRuntimeScoreRetire,
  encodeRuntimeScoreStatus,
  type RuntimeScoreCandidate,
  type RuntimeScoreControl,
  type RuntimeScoreOwner,
  type RuntimeScoreResult,
  type RuntimeScoreStatus,
  type RuntimeScoreClipsFeedback,
  type RuntimeScoreClipsStatus,
  type RuntimeScoreSharedCandidate,
} from './runtime-score-protocol';
import {
  decodeRuntimeScoreSharedResult,
  decodeRuntimeScoreSharedSnapshot,
  encodeRuntimeScoreSharedControl,
  encodeRuntimeScoreSharedRead,
  type RuntimeScoreSharedControl,
  type RuntimeScoreSharedKind,
  type RuntimeScoreSharedRead,
  type RuntimeScoreSharedResult,
  type RuntimeScoreSharedSnapshot,
} from './runtime-score-shared-protocol';

import {
  CMD_MIXER_REVISION_CANCEL,
  CMD_MIXER_REVISION_INSPECT,
  CMD_MIXER_REVISION_PREPARE,
  CMD_MIXER_REVISION_PUBLISH,
  CMD_MIXER_REVISION_STATUS,
  CMD_MIXER_STRING_WRITE,
  CMD_MIXER_NUMBER_WRITE,
  decodeMixerRevisionReceipt,
  decodeMixerRevisionStatus,
  encodeMixerRevisionCommand,
  encodeMixerStringWrite,
  encodeMixerNumberWrite,
  type MixerRevisionCandidate,
  type MixerRevisionFence,
  type MixerRevisionReply,
  type MixerRevisionStatus,
  type MixerStringWrite,
  type MixerNumberWrite,
} from './mixer-revision-protocol';
import {
  CMD_ROUTE_STATUS,
  CMD_ROUTE_PREPARE,
  CMD_ROUTE_PUBLISH,
  CMD_ROUTE_CANCEL,
  CMD_ROUTE_INSPECT,
  CMD_ROUTE_CONTROL,
  decodeMixerRoutingStatus,
  encodeMixerRoutingControl,
  encodeMixerRoutingPrepare,
  type MixerRoutingControl,
  type MixerRoutingCandidate,
  type MixerRoutingStatus,
} from './mixer-routing-protocol';

// Status codes (from engine protocol)
const STATUS_OK = 0x00;
const STATUS_ERROR = 0x01;

export interface EngineClientOptions {
  /** Per-launch credentials for managed TCP sessions. */
  curve?: EngineCurve;
  /** ZMQ endpoint (default: tcp://localhost:5555) */
  endpoint?: string;
  /** ZMQ pub/sub endpoint for engine state events (default: endpoint port + 1; supply explicitly for non-TCP transports) */
  pubEndpoint?: string;
  /** Connection timeout in ms (default: 5000) */
  timeout?: number;
}

interface EngineLaunchOwner {
  readonly name: string;
  readonly hasLegacyReadySignal: () => boolean;
}

const LAUNCH_NAME_QUERY = 'launch-name-v1';

export type EngineStateListener = (snapshot: EngineStateSnapshot) => void;
export type EngineMeterListener = (frame: DecodedMeterFrame) => void;

enum GateWriteReceipt {
  Drained = 0,
  Rejected = 1,
  Fenced = 2,
  Unavailable = 3,
  Queued = 4,
}

export type BatchChannelWriteOutcome = 'accepted' | 'not-applied' | 'unknown';

export interface BatchChannelWriteResult {
  ok: boolean;
  message: string;
  ambiguous?: true;
  resolve?: () => Promise<BatchChannelWriteOutcome>;
}

function binaryCommand(command: number, payload: Buffer): Buffer {
  const header = Buffer.alloc(5);
  header[0] = command;
  header.writeUInt32LE(payload.length, 1);
  return Buffer.concat([header, payload]);
}

interface EngineResponse {
  ok: boolean;
  message: string;
  payload: Buffer;
}

export type RuntimeScoreMutationReply =
  | { ok: true; result: RuntimeScoreResult }
  | { ok: false; message: string; ambiguous?: true };

export type RuntimeScoreStatusReply =
  | { ok: true; status: RuntimeScoreStatus }
  | { ok: false; message: string };

export type RuntimeScoreClipsStatusReply =
  | { ok: true; status: RuntimeScoreClipsStatus }
  | { ok: false; message: string };

export type RuntimeScoreClipsFeedbackReply =
  | { ok: true; feedback: RuntimeScoreClipsFeedback }
  | { ok: false; message: string };

export type RuntimeScoreSharedMutationReply =
  | { ok: true; result: RuntimeScoreSharedResult }
  | { ok: false; message: string; unsupported?: true; ambiguous?: true };

export type RuntimeScoreSharedSnapshotReply =
  | { ok: true; snapshot: RuntimeScoreSharedSnapshot }
  | { ok: false; message: string; unsupported?: true };

const EMPTY_PAYLOAD = Buffer.alloc(0);
const MAX_RUNTIME_SCORE_STATUS_ATTEMPTS = 3;
const RECOVERABLE_CONTROL_CODES = new Set([
  'admitted',
  'applied',
  'rejected',
  'dependency',
  'capacity',
  'unavailable',
]);

type RuntimeScoreMutationContext =
  | {
      command: typeof CMD_RUNTIME_SCORE_PUBLISH;
      identity: bigint;
      owner: RuntimeScoreOwner;
      expectedAppliedRevision: bigint;
      encode: () => Buffer;
    }
  | {
      command: typeof CMD_RUNTIME_SCORE_CONTROL;
      identity: bigint;
      owner: RuntimeScoreOwner;
      encode: () => Buffer;
    }
  | {
      command: typeof CMD_RUNTIME_SCORE_RETIRE;
      identity: 0n;
      owner: RuntimeScoreOwner;
      encode: () => Buffer;
    };

function encodeTextCommand(command: number, text: string): Buffer {
  const payload = Buffer.from(text, 'utf-8');
  const frame = Buffer.alloc(5 + payload.length);
  frame.writeUInt8(command, 0);
  frame.writeUInt32LE(payload.length, 1);
  payload.copy(frame, 5);
  return frame;
}

/** A definite rejection has no boundary receipt to poll for. */
export class SharedTransactionTransportError extends Error {
  constructor(
    message: string,
    readonly unreliableReply: boolean,
  ) {
    super(message);
    this.name = 'SharedTransactionTransportError';
  }
}

export class EngineClient {
  readonly #curve?: EngineCurve;
  private socket: Request | null = null;
  private subscriber: Subscriber | null = null;
  private endpoint: string;
  private pubEndpoint: string;
  private timeout: number;
  private stateListeners = new Set<EngineStateListener>();
  private meterListeners = new Set<EngineMeterListener>();
  private subscriptionLoop: Promise<void> | null = null;
  private subscriptionClosed = false;
  private subscriptionError: Error | null = null;
  private requestQueue: Promise<EngineResponse> = Promise.resolve({
    ok: true,
    message: '',
    payload: Buffer.alloc(0),
  });
  private disconnectPromise: Promise<void> | null = null;
  private gateWriter: Buffer | null = null;
  private gateWriteId = 0n;
  private verifiedCapabilities: EngineCapabilities | null = null;

  constructor(options: EngineClientOptions = {}) {
    this.#curve = options.curve;
    this.endpoint = options.endpoint ?? 'tcp://localhost:5555';
    this.pubEndpoint = options.pubEndpoint ?? derivePubEndpoint(this.endpoint);
    this.timeout = options.timeout ?? 5000;
  }

  private createRequestSocket(): Request {
    const socket = new Request();
    socket.sendTimeout = this.timeout;
    socket.receiveTimeout = this.timeout;
    socket.linger = 0;
    try {
      this.#curve?.configure(socket);
      socket.connect(this.endpoint);
      return socket;
    } catch (error) {
      socket.close();
      throw error;
    }
  }

  /**
   * Close and recreate the ZMQ REQ socket after a transport timeout or failure
   * so ZeroMQ's strict REQ/REP state machine is not left wedged in wait-for-reply.
   */
  private resetRequestSocket(): boolean {
    if (!this.socket || this.disconnectPromise || this.subscriptionClosed) {
      return false;
    }
    const oldSocket = this.socket;
    this.socket = null;
    try {
      oldSocket.close();
    } catch {
      // Best-effort close on a wedged or disconnected socket.
    }
    this.socket = this.createRequestSocket();
    return true;
  }

  /**
   * Connect to the blue-engine process.
   */
  async connect(): Promise<void> {
    if (this.socket) {
      return; // Already connected
    }

    this.socket = this.createRequestSocket();

    try {
      this.subscriber = new Subscriber();
      this.subscriber.linger = 0;
      this.#curve?.configure(this.subscriber);
      this.subscriber.subscribe(ENGINE_STATE_TOPIC);
      if (this.meterListeners.size > 0) {
        this.subscriber.subscribe(ENGINE_METERS_TOPIC);
      }
      this.subscriber.connect(this.pubEndpoint);
    } catch (error) {
      await this.disconnect(false);
      throw error;
    }
    this.subscriptionClosed = false;
    this.subscriptionError = null;
    this.gateWriter = null;
    this.verifiedCapabilities = null;
    this.subscriptionLoop = this.consumeStateEvents().catch((error: unknown) => {
      const normalizedError = error instanceof Error ? error : new Error(String(error));
      this.subscriptionError = normalizedError;

      if (!this.subscriptionClosed) {
        console.warn(`[EngineClient] engine.state subscriber failed: ${normalizedError.message}`);
      }
    });
  }

  /**
   * Disconnect from the engine.
   */
  async disconnect(destroyEngine = true): Promise<void> {
    if (this.disconnectPromise) {
      return this.disconnectPromise;
    }

    const disconnectPromise = this.performDisconnect(destroyEngine);
    this.disconnectPromise = disconnectPromise;
    try {
      await disconnectPromise;
    } finally {
      if (this.disconnectPromise === disconnectPromise) {
        this.disconnectPromise = null;
      }
    }
  }

  private async performDisconnect(destroyEngine: boolean): Promise<void> {
    this.subscriptionClosed = true;
    this.gateWriter = null;

    const subscriber = this.subscriber;
    this.subscriber = null;
    const subscriptionLoop = this.subscriptionLoop;
    this.subscriptionLoop = null;
    const socket = this.socket;

    if (subscriber) {
      try {
        subscriber.close();
      } catch {
        // The native socket may already be closed during process teardown.
      }
    }

    if (socket && destroyEngine) {
      try {
        await this.sendRaw(CMD_DESTROY_ENGINE);
      } catch {
        // The engine process may already be gone.
      }
    }

    this.socket = null;
    if (socket) {
      try {
        socket.close();
      } catch {
        // The native socket may already be closed during process teardown.
      }
    }

    // Closing the socket rejects any in-flight request and lets queued
    // requests observe the disconnected state. Wait for both to settle before
    // allowing the host process to tear down the native addon.
    try {
      await this.requestQueue;
    } catch {
      // sendRaw normalizes request failures, but keep teardown best-effort.
    }

    if (subscriptionLoop) {
      try {
        await subscriptionLoop;
      } catch {
        // consumeStateEvents suppresses expected close errors.
      }
    }

    this.subscriptionError = null;
    this.gateWriter = null;
    this.verifiedCapabilities = null;
  }

  async getCapabilities(): Promise<{
    ok: boolean;
    capabilities?: EngineCapabilities;
    message: string;
  }> {
    const response = await this.sendRaw(CMD_GET_CAPABILITIES);
    if (!response.ok) {
      return { ok: false, message: response.message };
    }
    try {
      const capabilities = decodeEngineCapabilitiesJson(response.message);
      return { ok: true, capabilities, message: '' };
    } catch (error) {
      return {
        ok: false,
        message: error instanceof Error ? error.message : 'Invalid engine capabilities',
      };
    }
  }

  /**
   * Send a raw command and parse the response.
   * Response format: [status: uint8][msg_len: uint32 LE][message: bytes]
   * All requests must use the 5-byte header format, even with no payload.
   */
  private async sendRaw(cmd: number, payload?: Buffer): Promise<EngineResponse> {
    const { response } = await this.sendRawWithTransport(cmd, payload);
    return response;
  }

  private async sendRawWithTransport(
    cmd: number,
    payload?: Buffer,
    canSend?: () => boolean,
    staleMessage = 'Runtime Score revision was superseded before publication.',
  ): Promise<{ response: EngineResponse; unreliableReply: boolean }> {
    let unreliableReply = false;
    const response = await (this.requestQueue = this.requestQueue
      .then(async () => {
        if (!this.socket) {
          throw new Error('EngineClient not connected. Call connect() first.');
        }

        if (canSend && !canSend()) {
          return {
            ok: false,
            message: staleMessage,
            payload: EMPTY_PAYLOAD,
          };
        }

        let data: Buffer;
        if (payload) {
          data = payload;
        } else {
          // Always use 5-byte header format, even for no-payload commands
          data = Buffer.alloc(5);
          data.writeUInt8(cmd, 0);
          data.writeUInt32LE(0, 1);
        }

        try {
          await this.socket.send(data);

          const [reply] = await this.socket.receive();
          const respBuf = reply as Buffer;

          if (respBuf.length < 5) {
            unreliableReply = true;
            return { ok: false, message: 'Invalid response (too short)', payload: Buffer.alloc(0) };
          }

          const status = respBuf.readUInt8(0);
          const msgLen = respBuf.readUInt32LE(1);
          if (respBuf.length !== 5 + msgLen) {
            unreliableReply = true;
            return {
              ok: false,
              message: 'Invalid response (length mismatch)',
              payload: Buffer.alloc(0),
            };
          }
          if (status !== STATUS_OK && status !== STATUS_ERROR) {
            unreliableReply = true;
            return { ok: false, message: 'Invalid response status', payload: EMPTY_PAYLOAD };
          }
          const rawPayload = msgLen > 0 ? respBuf.subarray(5, 5 + msgLen) : EMPTY_PAYLOAD;
          const message = rawPayload.toString('utf-8');

          return { ok: status === STATUS_OK, message, payload: rawPayload };
        } catch (error: unknown) {
          unreliableReply = true;
          this.resetRequestSocket();
          throw error;
        }
      })
      .catch((error: unknown) => {
        // Ensure the queue remains functional even after an error
        return {
          ok: false,
          message: error instanceof Error ? error.message : String(error),
          payload: Buffer.alloc(0),
        };
      }));
    return { response, unreliableReply };
  }

  /**
   * Create the Csound engine instance.
   * Must be called before any other command.
   */
  async createEngine(launchOwner?: EngineLaunchOwner): Promise<{ ok: boolean; message: string }> {
    let ownedName: string | undefined;
    if (launchOwner) {
      const reply = await this.sendCommand(CMD_GET_SHM_NAME, LAUNCH_NAME_QUERY);
      if (!reply.ok) return reply;
      if (reply.message === `${LAUNCH_NAME_QUERY}:${launchOwner.name}`) {
        ownedName = launchOwner.name;
      } else if (this.#curve && !reply.message.startsWith(`${LAUNCH_NAME_QUERY}:`)) {
        return {
          ok: false,
          message: 'Blue Engine TCP requires launch-name-v1 ownership verification.',
        };
      } else if (!reply.message && !launchOwner.hasLegacyReadySignal()) {
        return {
          ok: false,
          message:
            'Blue Engine could not verify TCP startup ownership. Update Blue Engine or enable shared memory.',
        };
      } else if (reply.message && reply.message.replace(/^\//, '') !== launchOwner.name) {
        return {
          ok: false,
          message: 'Endpoint contention: a different Blue Engine owns the TCP port.',
        };
      }
    }
    if (!this.verifiedCapabilities) {
      const capabilityResult = await this.getCapabilities();
      if (!capabilityResult.ok || !capabilityResult.capabilities) {
        await this.disconnect(false);
        return {
          ok: false,
          message: `Engine capability handshake failed: ${capabilityResult.message}`,
        };
      }
      if (capabilityResult.capabilities.protocolVersion !== BLUE_ENGINE_PROTOCOL_VERSION) {
        const actualVersion = capabilityResult.capabilities.protocolVersion;
        await this.disconnect(false);
        return {
          ok: false,
          message:
            `Blue Engine protocol mismatch: expected ${BLUE_ENGINE_PROTOCOL_VERSION}, ` +
            `received ${actualVersion}`,
        };
      }
      if (!capabilityResult.capabilities.features.includes(AUTOMATION_DECIMAL_FEATURE)) {
        await this.disconnect(false);
        return {
          ok: false,
          message: `Blue Engine is missing required capability: ${AUTOMATION_DECIMAL_FEATURE}`,
        };
      }
      this.verifiedCapabilities = capabilityResult.capabilities;
      if (
        this.meterListeners.size > 0 &&
        hasEngineFeature(capabilityResult.capabilities, MIXER_METERING_FEATURE)
      ) {
        this.subscribeMeters();
      }
    }

    // A spawned session must start empty. Report duplicate creation without
    // sending a destroy command to its TCP endpoint.
    let resp = await this.beginGateWriter(CMD_CREATE_ENGINE, ownedName);
    if (!launchOwner && !resp.ok && resp.message.includes('Engine already created')) {
      await this.destroyEngine();
      resp = await this.beginGateWriter(CMD_CREATE_ENGINE);
    }
    return resp;
  }

  /**
   * Destroy the engine instance.
   */
  async destroyEngine(): Promise<{ ok: boolean; message: string }> {
    this.gateWriter = null;
    return this.sendRaw(CMD_DESTROY_ENGINE);
  }

  /**
   * Set a Csound option (e.g., '-odac', '-d').
   */
  async setOption(option: string): Promise<{ ok: boolean; message: string }> {
    return this.sendCommand(CMD_SET_OPTION, option);
  }

  /**
   * Compile a Csound orchestra string.
   */
  async compileOrc(orchestra: string): Promise<{ ok: boolean; message: string }> {
    return this.sendCommand(CMD_COMPILE_ORC, orchestra);
  }

  /**
   * Submit a Csound score string.
   */
  async readScore(score: string): Promise<{ ok: boolean; message: string }> {
    return this.sendCommand(CMD_READ_SCORE, score);
  }

  /**
   * Evaluate using the legacy running performance commands. A lost reply
   * leaves delivery uncertain, so the original text is never sent again.
   */
  async evaluateRealtime(
    language: 'orchestra' | 'score',
    text: string,
    canSend: () => boolean,
  ): Promise<{ kind: 'accepted' | 'failed' | 'uncertain' | 'rejected'; message: string }> {
    const command = language === 'orchestra' ? CMD_COMPILE_ORC : CMD_READ_SCORE;
    const frame = encodeTextCommand(command, text);
    if (text.includes('\0') || frame.toString('utf-8', 5) !== text) {
      return { kind: 'rejected', message: 'This text cannot be sent to Csound verbatim.' };
    }

    let authorized = false;
    const { response, unreliableReply } = await this.sendRawWithTransport(
      command,
      frame,
      () => {
        authorized = canSend();
        return authorized;
      },
      'Project Audio changed before the evaluation could be sent.',
    );

    if (unreliableReply) return { kind: 'uncertain', message: response.message };
    if (!authorized) return { kind: 'rejected', message: response.message };
    return { kind: response.ok ? 'accepted' : 'failed', message: response.message };
  }

  /**
   * Start Csound performance.
   */
  async start(): Promise<{ ok: boolean; message: string }> {
    return this.beginGateWriter(CMD_START);
  }

  private async beginGateWriter(
    command: typeof CMD_CREATE_ENGINE | typeof CMD_START,
    launchName?: string,
  ): Promise<EngineResponse> {
    const writer =
      launchName ||
      (this.verifiedCapabilities &&
        hasEngineFeature(this.verifiedCapabilities, ORDERED_GATE_WRITE_FEATURE))
        ? randomBytes(16)
        : null;
    // The receiver checks this name in the same operation as CREATE. The
    // distinct command also fails closed on an older receiver after reconnect.
    const wireCommand = launchName ? CMD_CREATE_OWNED_ENGINE : command;
    const payload = launchName ? Buffer.concat([writer!, Buffer.from(launchName, 'utf8')]) : writer;
    const { response, unreliableReply } = await this.sendRawWithTransport(
      wireCommand,
      payload ? binaryCommand(wireCommand, payload) : undefined,
    );
    if (response.ok) {
      this.gateWriter = writer;
      this.gateWriteId = 0n;
    } else if (unreliableReply) {
      this.gateWriter = null;
    }
    return response;
  }

  /**
   * Stop Csound performance.
   */
  async stop(): Promise<{ ok: boolean; message: string }> {
    this.gateWriter = null;
    return this.sendRaw(CMD_STOP);
  }

  async getEngineState(): Promise<{ ok: boolean; state?: EngineStateSnapshot; message: string }> {
    const resp = await this.sendRaw(CMD_GET_ENGINE_STATE);
    if (!resp.ok) {
      return { ok: false, message: resp.message };
    }

    return {
      ok: true,
      state: decodeEngineStatePayload(resp.payload),
      message: resp.message,
    };
  }

  supportsLiveOrchestra(): boolean {
    return (
      this.supportsRuntimeScoreShared() &&
      this.featureGuard(LIVE_ORCHESTRA_FEATURE, 'Live Orchestra changes').ok
    );
  }

  supportsLiveOrchestraStructural(): boolean {
    return (
      this.supportsLiveOrchestra() &&
      this.featureGuard(LIVE_ORCHESTRA_STRUCTURAL_FEATURE, 'Live Orchestra owner changes').ok
    );
  }

  async sendOrchestraRevision(
    request: OrchestraRevisionRequest,
    canSend?: () => boolean,
  ): Promise<OrchestraRevisionReply> {
    if (!this.supportsLiveOrchestra())
      return { ok: false, message: 'Shared live Orchestra changes are unavailable.' };
    if (
      ((request.kind === 'prepare' && 'operations' in request) ||
        (request.kind === 'status' && request.initializationAfter !== undefined)) &&
      !this.supportsLiveOrchestraStructural()
    )
      return { ok: false, message: 'Live Orchestra owner changes are unavailable.' };
    const command = ORCHESTRA_COMMAND[request.kind];
    let payload: Buffer;
    try {
      payload = binaryCommand(command, encodeOrchestraRevision(request));
    } catch (error) {
      return { ok: false, message: String(error) };
    }
    const { response, unreliableReply } = await this.sendRawWithTransport(
      command,
      payload,
      canSend,
      'Orchestra request superseded.',
    );
    if (!response.ok)
      return {
        ok: false,
        message: response.message,
        ...(unreliableReply ? { uncertain: true } : {}),
      };
    try {
      return { ok: true, receipt: decodeOrchestraRevision(response.payload, request) };
    } catch (error) {
      return { ok: false, message: String(error), uncertain: true };
    }
  }

  supportsLiveMixerRouteAutomation(): boolean {
    return (
      this.supportsLiveMixerRouting() &&
      this.featureGuard(LIVE_MIXER_ROUTE_AUTOMATION_FEATURE, 'Live mixer route automation').ok
    );
  }

  supportsLiveMixerRouting(): boolean {
    return (
      this.supportsLiveMixerRevision() &&
      this.featureGuard(LIVE_MIXER_ROUTING_FEATURE, 'Live mixer routing').ok
    );
  }

  async getMixerRoutingStatus(): Promise<
    { ok: true; status: MixerRoutingStatus } | { ok: false; message: string }
  > {
    if (!this.supportsLiveMixerRouting())
      return { ok: false, message: 'Live mixer routing is unavailable.' };
    const response = await this.sendRaw(CMD_ROUTE_STATUS);
    if (!response.ok) return { ok: false, message: response.message };
    try {
      return { ok: true, status: decodeMixerRoutingStatus(response.payload) };
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
  }

  prepareMixerRouting(candidate: MixerRoutingCandidate) {
    return this.sendRouteRevision(CMD_ROUTE_PREPARE, candidate.fence, () =>
      encodeMixerRoutingPrepare(candidate),
    );
  }
  publishMixerRouting(fence: MixerRevisionFence, canSend?: () => boolean) {
    return this.sendRouteRevision(CMD_ROUTE_PUBLISH, fence, undefined, canSend);
  }
  cancelMixerRouting(fence: MixerRevisionFence) {
    return this.sendRouteRevision(CMD_ROUTE_CANCEL, fence);
  }
  inspectMixerRouting(fence: MixerRevisionFence) {
    return this.sendRouteRevision(CMD_ROUTE_INSPECT, fence);
  }
  private async sendRouteRevision(
    command: number,
    fence: MixerRevisionFence,
    encode = () => encodeMixerRevisionCommand(fence),
    canSend?: () => boolean,
  ): Promise<MixerRevisionReply> {
    if (!this.supportsLiveMixerRouting())
      return { ok: false, message: 'Live mixer routing is unavailable.' };
    let payload: Buffer;
    try {
      payload = encode();
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
    return this.publishWithInspection(command, fence, payload, canSend, true);
  }
  writeMixerRoutingControl(input: MixerRoutingControl, canSend?: () => boolean) {
    return this.writeMixerControl(
      CMD_ROUTE_CONTROL,
      input.fence,
      () => encodeMixerRoutingControl(input),
      canSend,
    );
  }

  supportsLiveMixerRevision(): boolean {
    return this.featureGuard(LIVE_MIXER_REVISION_FEATURE, 'Live mixer revisions').ok;
  }

  supportsLiveMixerInstruments(): boolean {
    return this.featureGuard(LIVE_MIXER_INSTRUMENT_FEATURE, 'Reusable mixer processors').ok;
  }

  async getMixerRevisionStatus(): Promise<
    { ok: true; status: MixerRevisionStatus } | { ok: false; message: string }
  > {
    const guard = this.featureGuard(LIVE_MIXER_REVISION_FEATURE, 'Live mixer revisions');
    if (!guard.ok) return guard;
    const response = await this.sendRaw(CMD_MIXER_REVISION_STATUS);
    if (!response.ok) return { ok: false, message: response.message };
    try {
      return { ok: true, status: decodeMixerRevisionStatus(response.payload) };
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
  }

  prepareMixerRevision(candidate: MixerRevisionCandidate): Promise<MixerRevisionReply> {
    return this.sendMixerRevision(
      CMD_MIXER_REVISION_PREPARE,
      candidate.fence,
      candidate.chains,
      undefined,
      candidate.coldOwners,
    );
  }

  publishMixerRevision(
    fence: MixerRevisionFence,
    canSend?: () => boolean,
  ): Promise<MixerRevisionReply> {
    return this.sendMixerRevision(CMD_MIXER_REVISION_PUBLISH, fence, undefined, canSend);
  }

  cancelMixerRevision(fence: MixerRevisionFence): Promise<MixerRevisionReply> {
    return this.sendMixerRevision(CMD_MIXER_REVISION_CANCEL, fence);
  }

  inspectMixerRevision(fence: MixerRevisionFence): Promise<MixerRevisionReply> {
    return this.sendMixerRevision(CMD_MIXER_REVISION_INSPECT, fence);
  }

  writeMixerString(update: MixerStringWrite, canSend?: () => boolean): Promise<MixerRevisionReply> {
    return this.writeMixerControl(
      CMD_MIXER_STRING_WRITE,
      update.fence,
      () => encodeMixerStringWrite(update),
      canSend,
    );
  }

  writeMixerNumber(update: MixerNumberWrite, canSend?: () => boolean): Promise<MixerRevisionReply> {
    return this.writeMixerControl(
      CMD_MIXER_NUMBER_WRITE,
      update.fence,
      () => encodeMixerNumberWrite(update),
      canSend,
    );
  }

  private async writeMixerControl(
    command: number,
    fence: MixerRevisionFence,
    encode: () => Buffer,
    canSend?: () => boolean,
  ): Promise<MixerRevisionReply> {
    if (
      command >= CMD_ROUTE_PREPARE &&
      command <= CMD_ROUTE_CONTROL &&
      !this.supportsLiveMixerRouting()
    )
      return { ok: false, message: 'Live mixer routing is unavailable.' };
    const guard = this.featureGuard(LIVE_MIXER_REVISION_FEATURE, 'Live mixer revisions');
    if (!guard.ok) return guard;
    let payload: Buffer;
    try {
      payload = binaryCommand(command, encode());
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
    const { response, unreliableReply } = await this.sendRawWithTransport(
      command,
      payload,
      canSend,
      'The mixer effect control binding is no longer current.',
    );
    if (!response.ok)
      return {
        ok: false,
        message: response.message,
        ...(unreliableReply ? { uncertain: true } : {}),
      };
    try {
      return { ok: true, receipt: decodeMixerRevisionReceipt(response.payload, fence) };
    } catch (error) {
      return {
        ok: false,
        message: error instanceof Error ? error.message : String(error),
        uncertain: true,
      };
    }
  }

  private async sendMixerRevision(
    command: number,
    fence: MixerRevisionFence,
    chains?: MixerRevisionCandidate['chains'],
    canSend?: () => boolean,
    coldOwners?: MixerRevisionCandidate['coldOwners'],
  ): Promise<MixerRevisionReply> {
    const guard = this.featureGuard(LIVE_MIXER_REVISION_FEATURE, 'Live mixer revisions');
    if (!guard.ok) return guard;
    let payload: Buffer;
    try {
      const reportColdFailure =
        !!coldOwners?.length &&
        this.featureGuard(LIVE_MIXER_FAILURE_FEATURE, 'Live mixer effect diagnostics').ok;
      const reportCapacityReason =
        reportColdFailure &&
        this.featureGuard(LIVE_MIXER_CAPACITY_FEATURE, 'Live mixer capacity diagnostics').ok;
      payload = encodeMixerRevisionCommand(
        fence,
        chains,
        coldOwners,
        reportColdFailure,
        reportCapacityReason,
      );
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
    return this.publishWithInspection(command, fence, payload, canSend, false);
  }

  private async publishWithInspection(
    command: number,
    fence: MixerRevisionFence,
    payload: Buffer,
    canSend: (() => boolean) | undefined,
    routing: boolean,
  ): Promise<MixerRevisionReply> {
    const inspect = routing ? CMD_ROUTE_INSPECT : CMD_MIXER_REVISION_INSPECT;
    const prepare = routing ? CMD_ROUTE_PREPARE : CMD_MIXER_REVISION_PREPARE;
    const cancel = routing ? CMD_ROUTE_CANCEL : CMD_MIXER_REVISION_CANCEL;
    const send = async (kind: number, body: Buffer, isCurrent?: () => boolean) => {
      const { response, unreliableReply } = await this.sendRawWithTransport(
        kind,
        binaryCommand(kind, body),
        isCurrent,
        'Mixer edit superseded before publication.',
      );
      if (!response.ok) {
        return {
          ok: false,
          message: response.message,
          ...(unreliableReply ? { uncertain: true } : {}),
        } satisfies MixerRevisionReply;
      }
      try {
        return {
          ok: true,
          receipt: decodeMixerRevisionReceipt(response.payload, fence),
        } satisfies MixerRevisionReply;
      } catch (error) {
        return {
          ok: false,
          message: error instanceof Error ? error.message : String(error),
          uncertain: true,
        } satisfies MixerRevisionReply;
      }
    };

    const attempt = await send(command, payload, canSend);
    if (attempt.ok || !attempt.uncertain || command === inspect) return attempt;
    const inspected = await send(inspect, encodeMixerRevisionCommand(fence));
    if (!inspected.ok) return attempt;
    const { outcome } = inspected.receipt;
    if (
      outcome === 'unknown' ||
      (outcome === 'prepared' && command !== prepare) ||
      (outcome === 'pending' && command === cancel)
    ) {
      return send(command, payload, canSend);
    }
    return inspected;
  }

  supportsProjectInput(): boolean {
    return this.featureGuard(PROJECT_INPUT_FEATURE, 'Project input').ok;
  }

  supportsProjectEvaluate(): boolean {
    return this.featureGuard(PROJECT_EVALUATE_FEATURE, 'Project evaluation').ok;
  }

  projectInputBatch(
    batch: ProjectInputBatch,
    canSend?: () => boolean,
  ): Promise<ProjectPerformanceReply> {
    return this.sendProjectPerformanceCommand(
      CMD_PROJECT_INPUT_BATCH,
      () => encodeProjectInputBatch(batch),
      (payload) => ({ receipt: decodeProjectPerformanceReceipt(payload, batch.identity) }),
      canSend,
    );
  }

  projectInputRelease(
    release: ProjectInputRelease,
    canSend?: () => boolean,
  ): Promise<ProjectPerformanceReply> {
    return this.sendProjectPerformanceCommand(
      CMD_PROJECT_INPUT_RELEASE,
      () => encodeProjectInputRelease(release),
      (payload) => ({ receipt: decodeProjectPerformanceReceipt(payload, release.identity) }),
      canSend,
    );
  }

  projectInputPanic(
    identity: ProjectPerformanceIdentity,
    canSend?: () => boolean,
  ): Promise<ProjectPerformanceReply> {
    return this.sendProjectPerformanceCommand(
      CMD_PROJECT_INPUT_PANIC,
      () => encodeProjectInputPanic(identity),
      (payload) => ({ receipt: decodeProjectPerformanceReceipt(payload, identity) }),
      canSend,
    );
  }

  projectEvaluate(
    evaluation: ProjectEvaluate,
    canSend?: () => boolean,
  ): Promise<ProjectPerformanceReply> {
    return this.sendProjectPerformanceCommand(
      CMD_PROJECT_EVALUATE,
      () => encodeProjectEvaluate(evaluation),
      (payload) => ({ receipt: decodeProjectPerformanceReceipt(payload, evaluation.identity) }),
      canSend,
    );
  }

  readProjectInputReceipts(
    identity: ProjectPerformanceIdentity,
    canSend?: () => boolean,
  ): Promise<ProjectPerformanceReadReply> {
    return this.sendProjectPerformanceCommand(
      CMD_PROJECT_INPUT_READ,
      () => encodeProjectInputRead(identity),
      (payload) => ({ receipts: decodeProjectPerformanceReceipts(payload, identity) }),
      canSend,
    );
  }

  private async sendProjectPerformanceCommand<T>(
    command: number,
    encode: () => Buffer,
    decode: (payload: Buffer) => T,
    canSend?: () => boolean,
  ): Promise<
    ({ ok: true } & T) | { ok: false; message: string; unsupported?: true; uncertain?: true }
  > {
    const guard =
      command === CMD_PROJECT_EVALUATE
        ? this.featureGuard(PROJECT_EVALUATE_FEATURE, 'Project evaluation')
        : this.featureGuard(PROJECT_INPUT_FEATURE, 'Project input');
    if (!guard.ok) return { ...guard, unsupported: true };
    let payload: Buffer;
    try {
      payload = encode();
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
    const { response, unreliableReply } = await this.sendRawWithTransport(
      command,
      binaryCommand(command, payload),
      canSend,
      'Project audio changed before the request could be sent.',
    );
    if (!response.ok)
      return {
        ok: false,
        message: response.message,
        ...(unreliableReply ? { uncertain: true } : {}),
      };
    try {
      return { ok: true, ...decode(response.payload) };
    } catch (error) {
      return {
        ok: false,
        message: error instanceof Error ? error.message : String(error),
        uncertain: true,
      };
    }
  }

  supportsRuntimeScore(): boolean {
    return (
      this.featureGuard(RUNTIME_SCORE_FEATURE, 'Runtime Score commands').ok &&
      this.featureGuard(RUNTIME_SCORE_CHANNEL_ORDER_FEATURE, 'Runtime Score channel ordering').ok
    );
  }

  supportsRuntimeScoreClips(): boolean {
    return this.runtimeScoreClipsGuard().ok;
  }

  supportsRuntimeScoreClipsFeedback(): boolean {
    return this.runtimeScoreClipsFeedbackGuard().ok;
  }

  supportsPrivateMachines(): boolean {
    return (
      this.supportsSharedAudition() &&
      this.featureGuard(SHARED_PRIVATE_MACHINES_FEATURE, 'Private Machines').ok
    );
  }
  supportsMachineAutomation(): boolean {
    return (
      this.supportsPrivateMachines() &&
      this.featureGuard(SHARED_MACHINE_AUTOMATION_FEATURE, 'Live Machine automation').ok
    );
  }

  supportsSharedAudition(): boolean {
    return (
      this.supportsRuntimeScoreShared() &&
      this.featureGuard(SHARED_AUDITION_FEATURE, 'Shared audition').ok
    );
  }

  async readSharedTransaction(owner: RuntimeScoreOwner, after = 0n) {
    if (!this.supportsSharedAudition()) throw new Error('Shared audition is unavailable.');
    const { response } = await this.sendRawWithTransport(
      SHARED_TRANSACTION_COMMAND.read,
      encodeSharedTransactionRead(owner, after),
    );
    if (!response.ok) throw new Error(response.message);
    return decodeSharedTransactionSnapshot(response.payload);
  }

  async sendSharedTransaction(
    request: SharedStage | SharedInputStage | SharedDecision,
    canSend?: () => boolean,
  ) {
    if (!this.supportsSharedAudition()) throw new Error('Shared audition is unavailable.');
    if ('input' in request && !this.supportsProjectInput())
      throw new Error('Managed input is unavailable.');
    if (
      (('machines' in request && request.machines) || ('values' in request && request.values)) &&
      !this.supportsPrivateMachines()
    )
      throw new Error('This engine does not support private Machines.');
    if (
      'values' in request &&
      request.values?.some((row) => row.automation) &&
      !this.supportsMachineAutomation()
    )
      throw new Error('This engine does not support live Machine automation.');
    const frame = 'action' in request ? encodeSharedDecision(request) : encodeSharedStage(request);
    const { response, unreliableReply } = await this.sendRawWithTransport(
      frame[0]!,
      frame,
      canSend,
      'Shared operation superseded before delivery',
    );
    if (!response.ok) throw new SharedTransactionTransportError(response.message, unreliableReply);
    const result = decodeSharedReceipt(response.payload);
    if (result.command !== request.command || result.candidate !== request.candidate)
      throw new Error('Shared receipt belongs to a different request.');
    return result;
  }

  supportsRuntimeScoreShared(): boolean {
    return this.featureGuard(RUNTIME_SCORE_SHARED_FEATURE, 'Shared Score commands').ok;
  }

  supportsRuntimeScoreSharedStock(): boolean {
    return this.featureGuard(RUNTIME_SCORE_SHARED_STOCK_FEATURE, 'Shared Csound Score playback').ok;
  }

  supportsRuntimeScoreSharedClearEnd(): boolean {
    return (
      this.supportsRuntimeScoreShared() &&
      this.featureGuard(RUNTIME_SCORE_SHARED_CLEAR_END_FEATURE, 'Shared Score range changes').ok
    );
  }

  async getRuntimeScoreSharedSnapshot(
    query?: RuntimeScoreSharedRead,
  ): Promise<RuntimeScoreSharedSnapshotReply> {
    const guard = this.featureGuard(RUNTIME_SCORE_SHARED_FEATURE, 'Shared Score commands');
    if (!guard.ok) return { ...guard, unsupported: true };
    const includeClipPhase = this.featureGuard(
      RUNTIME_SCORE_SHARED_CLIP_PHASE_FEATURE,
      'Shared clip phase',
    ).ok;
    try {
      const { response } = await this.sendRawWithTransport(
        CMD_RUNTIME_SCORE_SHARED_READ,
        encodeRuntimeScoreSharedRead(query, includeClipPhase),
      );
      if (!response.ok) return { ok: false, message: response.message };
      const snapshot = decodeRuntimeScoreSharedSnapshot(response.payload, includeClipPhase);
      if (
        query?.owner &&
        snapshot.readiness === 'ready' &&
        (query.owner.sessionId !== snapshot.owner.sessionId ||
          query.owner.generation !== snapshot.owner.generation)
      ) {
        return { ok: false, message: 'Shared Score snapshot belongs to another session' };
      }
      return { ok: true, snapshot };
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
  }

  async publishRuntimeScoreShared(
    candidate: RuntimeScoreSharedCandidate,
    canSend?: () => boolean,
  ): Promise<RuntimeScoreSharedMutationReply> {
    if (candidate.trackInstrumentTargets?.length && !this.supportsLiveOrchestraStructural())
      return { ok: false, message: 'Live Track instrument changes are unavailable.' };
    return this.sendRuntimeScoreSharedMutation(
      CMD_RUNTIME_SCORE_SHARED_PUBLISH,
      candidate.revision,
      'publish',
      0n,
      () => encodeRuntimeScoreSharedPublish(candidate),
      canSend,
    );
  }

  async controlRuntimeScoreShared(
    control: RuntimeScoreSharedControl,
    canSend?: () => boolean,
  ): Promise<RuntimeScoreSharedMutationReply> {
    if (control.kind === 'seek' && control.clearBoundedEnd === true) {
      const guard = this.featureGuard(
        RUNTIME_SCORE_SHARED_CLEAR_END_FEATURE,
        'Shared Score range changes',
      );
      if (!guard.ok) {
        return {
          ...guard,
          unsupported: true,
          message: `${guard.message}. Press Stop, then Play to use the new render start.`,
        };
      }
    }
    return this.sendRuntimeScoreSharedMutation(
      CMD_RUNTIME_SCORE_SHARED_CONTROL,
      control.commandId,
      control.kind,
      'targetCommandId' in control ? control.targetCommandId : 0n,
      () => encodeRuntimeScoreSharedControl(control),
      canSend,
    );
  }

  private async sendRuntimeScoreSharedMutation(
    command: number,
    identity: bigint,
    kind: RuntimeScoreSharedKind,
    targetCommandId: bigint,
    encode: () => Buffer,
    canSend?: () => boolean,
  ): Promise<RuntimeScoreSharedMutationReply> {
    const guard = this.featureGuard(RUNTIME_SCORE_SHARED_FEATURE, 'Shared Score commands');
    if (!guard.ok) return { ...guard, unsupported: true };
    let encoded: Buffer;
    try {
      encoded = encode();
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
    try {
      const { response, unreliableReply } = await this.sendRawWithTransport(
        command,
        encoded,
        canSend,
        'Shared Score request was superseded before delivery',
      );
      if (!response.ok) {
        return {
          ok: false,
          message: response.message,
          ...(unreliableReply && { ambiguous: true }),
        };
      }
      const result = decodeRuntimeScoreSharedResult(response.payload);
      if (
        result.identity === identity &&
        result.kind === kind &&
        result.targetCommandId === targetCommandId
      ) {
        return { ok: true, result };
      }
      return {
        ok: false,
        ambiguous: true,
        message: 'Shared Score result belongs to another request',
      };
    } catch (error) {
      return {
        ok: false,
        ambiguous: true,
        message: error instanceof Error ? error.message : String(error),
      };
    }
  }

  private runtimeScoreClipsGuard(): ReturnType<EngineClient['featureGuard']> {
    for (const feature of [
      RUNTIME_SCORE_CLIPS_FEATURE,
      RUNTIME_SCORE_FEATURE,
      RUNTIME_SCORE_CHANNEL_ORDER_FEATURE,
    ]) {
      const guard = this.featureGuard(feature, 'Runtime Score Clips');
      if (!guard.ok) return guard;
    }
    return { ok: true };
  }

  private runtimeScoreClipsFeedbackGuard(): ReturnType<EngineClient['featureGuard']> {
    const clipsGuard = this.runtimeScoreClipsGuard();
    if (!clipsGuard.ok) return clipsGuard;
    return this.featureGuard(RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE, 'Runtime Score Clips feedback');
  }

  async getRuntimeScoreClipsStatus(
    owner?: RuntimeScoreOwner,
  ): Promise<RuntimeScoreClipsStatusReply> {
    const guard = this.runtimeScoreClipsGuard();
    if (!guard.ok) return guard;
    try {
      const { response } = await this.sendRawWithTransport(
        CMD_RUNTIME_SCORE_CLIPS_STATUS,
        encodeRuntimeScoreClipsStatus(owner),
      );
      if (!response.ok) return { ok: false, message: response.message };
      return { ok: true, status: decodeRuntimeScoreClipsStatus(response.payload) };
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
  }

  async getRuntimeScoreClipsFeedback(
    owner?: RuntimeScoreOwner,
  ): Promise<RuntimeScoreClipsFeedbackReply> {
    const guard = this.runtimeScoreClipsFeedbackGuard();
    if (!guard.ok) return guard;
    try {
      const { response } = await this.sendRawWithTransport(
        CMD_RUNTIME_SCORE_CLIPS_FEEDBACK,
        encodeRuntimeScoreClipsFeedback(owner),
      );
      if (!response.ok) return { ok: false, message: response.message };
      return { ok: true, feedback: decodeRuntimeScoreClipsFeedback(response.payload) };
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
  }

  async getRuntimeScoreStatus(
    owner?: RuntimeScoreOwner,
    commandId = 0n,
  ): Promise<RuntimeScoreStatusReply> {
    const reply = await this.getRuntimeScoreStatusInternal(owner, commandId);
    return reply.ok ? { ok: true, status: reply.status } : { ok: false, message: reply.message };
  }

  /** Abandon an unseen command under its original owner and identity, or return its retained outcome. */
  async resolveRuntimeScoreCommand(
    owner: RuntimeScoreOwner,
    commandId: bigint,
  ): Promise<RuntimeScoreStatusReply> {
    const reply = await this.getRuntimeScoreStatusInternal(
      owner,
      commandId,
      'abandon-unseen-command',
    );
    return reply.ok ? { ok: true, status: reply.status } : { ok: false, message: reply.message };
  }

  /** Resolve an uncertain publication. A confirmed unseen revision cannot be admitted later. */
  async resolveRuntimeScorePublication(
    owner: RuntimeScoreOwner,
    revision: bigint,
  ): Promise<RuntimeScoreStatusReply> {
    const reply = await this.getRuntimeScoreStatusInternal(owner, 0n, revision);
    return reply.ok ? { ok: true, status: reply.status } : { ok: false, message: reply.message };
  }

  private async getRuntimeScoreStatusInternal(
    owner?: RuntimeScoreOwner,
    commandId = 0n,
    resolve?: bigint | 'abandon-unseen-command',
  ): Promise<
    | { ok: true; status: RuntimeScoreStatus }
    | { ok: false; message: string; unreliableReply: boolean }
  > {
    const guard = this.featureGuard(RUNTIME_SCORE_FEATURE, 'Runtime Score commands');
    if (!guard.ok) return { ...guard, unreliableReply: false };
    let encoded: Buffer;
    try {
      encoded = encodeRuntimeScoreStatus(owner, commandId, resolve);
    } catch (error) {
      return {
        ok: false,
        message: error instanceof Error ? error.message : String(error),
        unreliableReply: false,
      };
    }
    const { response, unreliableReply } = await this.sendRawWithTransport(
      CMD_RUNTIME_SCORE_STATUS,
      encoded,
    );
    if (!response.ok) return { ok: false, message: response.message, unreliableReply };
    try {
      return { ok: true, status: decodeRuntimeScoreStatus(response.payload) };
    } catch (error) {
      return {
        ok: false,
        message: error instanceof Error ? error.message : String(error),
        unreliableReply: false,
      };
    }
  }

  async publishRuntimeScore(
    candidate: RuntimeScoreCandidate,
    canSend?: () => boolean,
  ): Promise<RuntimeScoreMutationReply> {
    return this.sendRuntimeScoreMutation(
      {
        command: CMD_RUNTIME_SCORE_PUBLISH,
        identity: candidate.revision,
        owner: candidate.owner,
        expectedAppliedRevision: candidate.expectedAppliedRevision,
        encode: () => {
          if (candidate.clips !== undefined) {
            const guard = this.runtimeScoreClipsGuard();
            if (!guard.ok) throw new Error(guard.message);
          }
          const hasWideFields = (events: RuntimeScoreCandidate['events']) =>
            events.some((event) => event.pfields.length > 64);
          if (
            hasWideFields(candidate.events) ||
            candidate.clips?.some(({ events }) => hasWideFields(events))
          ) {
            const guard = this.featureGuard(
              RUNTIME_SCORE_WIDE_PFIELDS_FEATURE,
              'Wide Runtime Score events',
            );
            if (!guard.ok) throw new Error(guard.message);
          }
          return encodeRuntimeScorePublish(candidate);
        },
      },
      canSend,
    );
  }

  async controlRuntimeScore(control: RuntimeScoreControl): Promise<RuntimeScoreMutationReply> {
    return this.sendRuntimeScoreMutation({
      command: CMD_RUNTIME_SCORE_CONTROL,
      identity: control.commandId,
      owner: control.owner,
      encode: () => encodeRuntimeScoreControl(control),
    });
  }

  async retireRuntimeScore(owner: RuntimeScoreOwner): Promise<RuntimeScoreMutationReply> {
    return this.sendRuntimeScoreMutation({
      command: CMD_RUNTIME_SCORE_RETIRE,
      identity: 0n,
      owner,
      encode: () => encodeRuntimeScoreRetire(owner),
    });
  }

  private async sendRuntimeScoreAttempt(
    command: number,
    identity: bigint,
    encoded: Buffer,
    canSend?: () => boolean,
  ): Promise<
    { ambiguous: true; message: string } | { ambiguous: false; reply: RuntimeScoreMutationReply }
  > {
    const { response, unreliableReply } = await this.sendRawWithTransport(
      command,
      encoded,
      canSend,
    );
    if (unreliableReply) {
      return { ambiguous: true, message: response.message };
    }
    if (!response.ok) {
      return { ambiguous: false, reply: { ok: false, message: response.message } };
    }
    try {
      const result = decodeRuntimeScoreResult(response.payload);
      if (result.identity !== identity) {
        throw new RangeError('Runtime Score response has the wrong identity');
      }
      return { ambiguous: false, reply: { ok: true, result } };
    } catch (error) {
      return {
        ambiguous: true,
        message: error instanceof Error ? error.message : String(error),
      };
    }
  }

  private async queryRuntimeScoreStatusForRecovery(
    owner: RuntimeScoreOwner,
    lookupId: bigint,
    initialError: string,
  ): Promise<{ ok: true; status: RuntimeScoreStatus } | { ok: false; message: string }> {
    let lastError = initialError;
    for (let attempt = 0; attempt < MAX_RUNTIME_SCORE_STATUS_ATTEMPTS; attempt++) {
      if (!this.socket || this.disconnectPromise || this.subscriptionClosed) {
        break;
      }
      const statusReply = await this.getRuntimeScoreStatusInternal(owner, lookupId);
      if (statusReply.ok) {
        return { ok: true, status: statusReply.status };
      }
      lastError = statusReply.message;
      if (!statusReply.unreliableReply) {
        break;
      }
    }
    return {
      ok: false,
      message: `Runtime Score status recovery failed after an uncertain reply (${initialError}): ${lastError}`,
    };
  }

  private resolveAmbiguousRuntimeScoreStatus(
    mutation: RuntimeScoreMutationContext,
    status: RuntimeScoreStatus,
  ): { action: 'retry' } | { action: 'return'; reply: RuntimeScoreMutationReply } {
    const sameOwner =
      status.owner.sessionId === mutation.owner.sessionId &&
      status.owner.generation === mutation.owner.generation;

    if (mutation.command === CMD_RUNTIME_SCORE_PUBLISH) {
      // Initial publication creates the engine session; before admission the engine
      // reports sessionId 0 with result stale-owner while keeping the same generation.
      if (
        mutation.expectedAppliedRevision === 0n &&
        status.owner.sessionId === 0n &&
        status.owner.generation === mutation.owner.generation
      ) {
        if (
          status.readiness === 'ready' &&
          status.acceptedRevision === 0n &&
          status.appliedRevision === 0n
        ) {
          return { action: 'retry' };
        }
        return {
          action: 'return',
          reply: {
            ok: false,
            ambiguous: true,
            message: `Runtime Score initial publication outcome is ambiguous (readiness: ${status.readiness})`,
          },
        };
      }

      if (!sameOwner || status.result.code === 'stale-owner') {
        return {
          action: 'return',
          reply: {
            ok: false,
            ambiguous: true,
            message: 'Runtime Score owner or generation changed; publication outcome is ambiguous',
          },
        };
      }

      if (status.appliedRevision === mutation.identity) {
        return {
          action: 'return',
          reply: {
            ok: true,
            result: {
              identity: mutation.identity,
              code: 'applied',
              effectiveFrame: status.appliedFrame,
            },
          },
        };
      }

      if (status.acceptedRevision === mutation.identity) {
        return {
          action: 'return',
          reply: {
            ok: true,
            result: {
              identity: mutation.identity,
              code: 'admitted',
              effectiveFrame: 0n,
            },
          },
        };
      }

      if (
        status.acceptedRevision < mutation.identity &&
        status.appliedRevision === mutation.expectedAppliedRevision
      ) {
        return { action: 'retry' };
      }

      return {
        action: 'return',
        reply: {
          ok: false,
          ambiguous: true,
          message: `Runtime Score publication revision ${mutation.identity} could not be established from status (accepted=${status.acceptedRevision}, applied=${status.appliedRevision})`,
        },
      };
    }

    if (!sameOwner || status.result.code === 'stale-owner') {
      return {
        action: 'return',
        reply: {
          ok: false,
          ambiguous: true,
          message: 'Runtime Score owner or generation changed; command outcome is ambiguous',
        },
      };
    }

    if (mutation.command === CMD_RUNTIME_SCORE_RETIRE) {
      return { action: 'retry' };
    }

    if (status.result.identity === mutation.identity) {
      if (RECOVERABLE_CONTROL_CODES.has(status.result.code)) {
        return { action: 'return', reply: { ok: true, result: status.result } };
      }
      if (status.result.code === 'not-seen') {
        return { action: 'retry' };
      }
      return {
        action: 'return',
        reply: {
          ok: false,
          ambiguous: true,
          message: `Runtime Score control command ${mutation.identity} status is ${status.result.code}`,
        },
      };
    }

    return {
      action: 'return',
      reply: {
        ok: false,
        ambiguous: true,
        message: `Runtime Score control command ${mutation.identity} could not be matched in status`,
      },
    };
  }

  private async sendRuntimeScoreMutation(
    mutation: RuntimeScoreMutationContext,
    canSend?: () => boolean,
  ): Promise<RuntimeScoreMutationReply> {
    const guard = this.featureGuard(RUNTIME_SCORE_FEATURE, 'Runtime Score commands');
    if (!guard.ok) return guard;

    let encoded: Buffer;
    try {
      encoded = mutation.encode();
    } catch (error) {
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }

    // A publication retry uses the same payload and revision. Only an explicit
    // abandonment query may fence it; normal recovery inspects the owner watermarks.
    const lookupId = mutation.command === CMD_RUNTIME_SCORE_CONTROL ? mutation.identity : 0n;
    for (let attempt = 0; attempt < 2; attempt++) {
      const sent = await this.sendRuntimeScoreAttempt(
        mutation.command,
        mutation.identity,
        encoded,
        attempt === 0 ? canSend : undefined,
      );
      if (!sent.ambiguous) return sent.reply;
      const lookup = await this.queryRuntimeScoreStatusForRecovery(
        mutation.owner,
        lookupId,
        sent.message,
      );
      if (!lookup.ok) return { ok: false, ambiguous: true, message: lookup.message };
      const decision = this.resolveAmbiguousRuntimeScoreStatus(mutation, lookup.status);
      if (decision.action === 'return') return decision.reply;
    }
    return {
      ok: false,
      ambiguous: true,
      message: 'Runtime Score mutation could not be confirmed after its same-identity retry.',
    };
  }

  onEngineState(listener: EngineStateListener): () => void {
    this.stateListeners.add(listener);
    return () => {
      this.stateListeners.delete(listener);
    };
  }

  onEngineMeters(listener: EngineMeterListener): () => void {
    const shouldSubscribe = this.meterListeners.size === 0;
    this.meterListeners.add(listener);
    if (shouldSubscribe) {
      this.subscribeMeters();
    }
    return () => {
      this.meterListeners.delete(listener);
      if (this.meterListeners.size === 0) {
        this.unsubscribeMeters();
      }
    };
  }

  subscribeMeters(): void {
    if (this.subscriber && !this.subscriptionClosed) {
      this.subscriber.subscribe(ENGINE_METERS_TOPIC);
    }
  }

  unsubscribeMeters(): void {
    if (this.subscriber && !this.subscriptionClosed) {
      this.subscriber.unsubscribe(ENGINE_METERS_TOPIC);
    }
  }

  /**
   * Send a command with a string payload.
   */
  private async sendCommand(
    cmd: number,
    payload: string,
  ): Promise<{ ok: boolean; message: string }> {
    return this.sendRaw(cmd, encodeTextCommand(cmd, payload));
  }

  /**
   * Create a named channel with an initial value.
   */
  async createChannel(
    name: string,
    initialValue: number,
  ): Promise<{ ok: boolean; message: string }> {
    const nameBuf = Buffer.from(name + '\0', 'utf-8');
    const valueBuf = Buffer.alloc(8);
    valueBuf.writeDoubleLE(initialValue, 0);
    const payload = Buffer.concat([nameBuf, valueBuf]);

    const cmdBuf = Buffer.alloc(5 + payload.length);
    cmdBuf.writeUInt8(CMD_CREATE_CHANNEL, 0);
    cmdBuf.writeUInt32LE(payload.length, 1);
    payload.copy(cmdBuf, 5);

    return this.sendRaw(CMD_CREATE_CHANNEL, cmdBuf);
  }

  /**
   * Set a channel value.
   */
  async setChannel(name: string, value: number): Promise<{ ok: boolean; message: string }> {
    if (!this.socket) {
      throw new Error('EngineClient not connected.');
    }
    const data = encodeSetChannel(name, value);
    return this.sendRaw(CMD_SET_CHANNEL, data);
  }

  /**
   * Get a channel value.
   */
  async getChannel(name: string): Promise<{ ok: boolean; value: number }> {
    if (!this.socket) {
      throw new Error('EngineClient not connected.');
    }
    const data = encodeGetChannel(name);
    const resp = await this.sendRaw(CMD_GET_CHANNEL, data);
    // Use raw payload buffer (not UTF-8 message) to avoid binary corruption
    if (resp.ok && resp.payload.length >= 8) {
      return { ok: true, value: resp.payload.readDoubleLE(0) };
    }
    return { ok: false, value: 0 };
  }

  /**
   * Get the shared memory region name.
   */
  async getShmName(): Promise<{ ok: boolean; message: string }> {
    return this.sendRaw(CMD_GET_SHM_NAME);
  }

  /**
   * Batch capabilities require the handshake to advertise their matching feature;
   * an older engine yields an explicit unsupported-runtime diagnostic instead of
   * a silent fallback.
   */
  private featureGuard(
    feature: string,
    label: string,
  ): { ok: true } | { ok: false; message: string } {
    if (!this.verifiedCapabilities) {
      return { ok: false, message: `${label} require a completed capability handshake` };
    }
    if (!hasEngineFeature(this.verifiedCapabilities, feature)) {
      return {
        ok: false,
        message: `Blue Engine is missing required capability: ${feature}`,
      };
    }
    return { ok: true };
  }

  private batchChannelsGuard(): { ok: true } | { ok: false; message: string } {
    return this.featureGuard(BATCH_CHANNELS_FEATURE, 'Batch channels');
  }

  private batchAutomationsGuard(): { ok: true } | { ok: false; message: string } {
    return this.featureGuard(BATCH_AUTOMATIONS_FEATURE, 'Batch automations');
  }

  hasVerifiedCapabilities(): boolean {
    return this.verifiedCapabilities !== null;
  }

  supportsBatchChannels(): boolean {
    return this.batchChannelsGuard().ok;
  }

  /**
   * Set multiple channels in one all-or-error round trip.
   * The engine validates the entire payload before applying any write.
   */
  async setChannels(
    entries: readonly BatchChannelEntry[],
    options?: { orderedGateWrite?: boolean; canSend?: () => boolean },
  ): Promise<BatchChannelWriteResult> {
    if (!this.socket) {
      return { ok: false, message: 'EngineClient not connected.' };
    }
    const guard = this.batchChannelsGuard();
    if (!guard.ok) {
      return guard;
    }
    let data: Buffer;
    try {
      data = encodeSetChannels(entries);
    } catch (error) {
      // The encoder ran before any packet was sent, so the caller can retry safely.
      return { ok: false, message: error instanceof Error ? error.message : String(error) };
    }
    if (
      options?.orderedGateWrite &&
      this.verifiedCapabilities &&
      hasEngineFeature(this.verifiedCapabilities, ORDERED_GATE_WRITE_FEATURE)
    ) {
      const writer = this.gateWriter;
      if (!writer) return { ok: false, message: 'No active ordered gate writer' };
      const identity = Buffer.alloc(24);
      writer.copy(identity);
      identity.writeBigUInt64LE(++this.gateWriteId, 16);
      const resolve = async () => (await this.orderedGateWrite(writer, identity)).outcome;
      const { outcome, message } = await this.orderedGateWrite(writer, identity, data.subarray(5));
      if (outcome === 'unknown') {
        return { ok: false, message, ambiguous: true, resolve };
      }
      return { ok: outcome === 'accepted', message };
    }
    const { response, unreliableReply } = await this.sendRawWithTransport(
      CMD_BATCH_SET_CHANNELS,
      data,
      options?.canSend,
      'The mixer effect binding is no longer current.',
    );
    if (
      unreliableReply ||
      (response.ok ? response.payload.length > 0 : !response.message || !isUtf8(response.payload))
    ) {
      return {
        ok: false,
        message: response.ok ? 'Invalid batch channel write reply' : response.message,
        ambiguous: true,
      };
    }
    return { ok: response.ok, message: response.message };
  }

  private async orderedGateWrite(
    writer: Buffer,
    identity: Buffer,
    body?: Buffer,
  ): Promise<{ outcome: BatchChannelWriteOutcome; message: string }> {
    // Only the first packet may contain values. A lookup fences any original still in flight.
    let payload = body ? Buffer.concat([identity, body]) : identity;
    for (let poll = 0; poll < 24; ++poll) {
      if (this.gateWriter !== writer)
        return { outcome: 'unknown', message: 'Gate writer was replaced' };
      const request = binaryCommand(CMD_ORDERED_GATE_WRITE, payload);
      const { response } = await this.sendRawWithTransport(
        CMD_ORDERED_GATE_WRITE,
        request,
        () => this.gateWriter === writer,
        'Gate writer was replaced',
      );
      const reply = response.payload;
      if (!response.ok || reply.length < 25 || !reply.subarray(0, 24).equals(identity)) {
        return {
          outcome: 'unknown',
          message: response.ok ? 'Invalid gate write receipt' : response.message,
        };
      }
      const code = reply[24];
      if (code === GateWriteReceipt.Rejected && reply.length > 25) {
        const reason = reply.subarray(25);
        if (isUtf8(reason)) return { outcome: 'not-applied', message: reason.toString('utf8') };
      }
      if (reply.length !== 25) return { outcome: 'unknown', message: 'Invalid gate write receipt' };
      if (code === GateWriteReceipt.Drained) return { outcome: 'accepted', message: '' };
      if (code === GateWriteReceipt.Fenced)
        return { outcome: 'not-applied', message: 'gate-write-fenced' };
      if (code === GateWriteReceipt.Unavailable)
        return {
          outcome: 'unknown',
          message: 'Gate write expired or belongs to another performance',
        };
      if (code !== GateWriteReceipt.Queued)
        return { outcome: 'unknown', message: 'Invalid gate write receipt' };
      // A mixed Score edit installs its fixed channels outside the batch FIFO. Confirm the
      // audio thread drained this write before a later edit is allowed to select its bank.
      payload = identity;
      await new Promise((resolve) => setTimeout(resolve, 5));
    }
    return { outcome: 'unknown', message: 'Timed out waiting for the gate write to drain' };
  }

  /**
   * Get multiple channel values in request order. Missing channels return
   * an error result with no partial value list.
   */
  async getChannels(
    names: readonly string[],
  ): Promise<{ ok: true; values: number[] } | { ok: false; message: string }> {
    if (!this.socket) {
      throw new Error('EngineClient not connected.');
    }
    const guard = this.batchChannelsGuard();
    if (!guard.ok) {
      return guard;
    }
    const data = encodeGetChannels(names);
    const resp = await this.sendRaw(CMD_BATCH_GET_CHANNELS, data);
    if (!resp.ok) {
      return { ok: false, message: resp.message };
    }
    try {
      const values = decodeBatchChannelValues(resp.payload);
      if (values.length !== names.length) {
        return { ok: false, message: 'Batch channel response count mismatch' };
      }
      return { ok: true, values };
    } catch (error) {
      return {
        ok: false,
        message: error instanceof Error ? error.message : String(error),
      };
    }
  }

  // ─── Automation Commands ───

  /**
   * Create an automation definition on the engine.
   * The engine will interpolate values and write to the named channel per k-cycle.
   */
  async createAutomation(
    name: string,
    curve: AutomationCurveCode,
    enabled: boolean,
    resolutionDecimal: string,
    points: AutomationPoint[],
  ): Promise<{ ok: boolean; message: string }> {
    const data = encodeCreateAutomation(name, curve, enabled, resolutionDecimal, points);
    return this.sendRaw(CMD_CREATE_AUTOMATION, data);
  }

  /**
   * Update an existing automation definition.
   * Same payload format as createAutomation.
   */
  async updateAutomation(
    name: string,
    curve: AutomationCurveCode,
    enabled: boolean,
    resolutionDecimal: string,
    points: AutomationPoint[],
  ): Promise<{ ok: boolean; message: string }> {
    const data = encodeUpdateAutomation(name, curve, enabled, resolutionDecimal, points);
    return this.sendRaw(CMD_UPDATE_AUTOMATION, data);
  }

  /**
   * Create multiple automation definitions atomically. An uncertain reply leaves the outcome unknown.
   */
  async createAutomations(
    entries: readonly BatchAutomationEntry[],
    canSend?: () => boolean,
  ): Promise<{ ok: true; ids: number[] } | { ok: false; message: string; uncertain?: true }> {
    if (!this.socket) {
      throw new Error('EngineClient not connected.');
    }
    const guard = this.batchAutomationsGuard();
    if (!guard.ok) {
      return guard;
    }
    const data = encodeBatchCreateAutomations(entries);
    const { response, unreliableReply } = await this.sendRawWithTransport(
      CMD_BATCH_CREATE_AUTOMATIONS,
      data,
      canSend,
      'The automation owner is no longer current.',
    );
    if (!response.ok) {
      return {
        ok: false,
        message: response.message,
        ...(unreliableReply ? { uncertain: true } : {}),
      };
    }
    try {
      const ids = decodeBatchAutomationIds(response.payload);
      if (ids.length !== entries.length) {
        return { ok: false, message: 'Batch automation response count mismatch', uncertain: true };
      }
      return { ok: true, ids };
    } catch (error) {
      return {
        ok: false,
        message: error instanceof Error ? error.message : String(error),
        uncertain: true,
      };
    }
  }

  /**
   * Update multiple existing automation definitions in one all-or-error round trip.
   */
  async updateAutomations(
    entries: readonly BatchAutomationEntry[],
  ): Promise<{ ok: boolean; message: string }> {
    if (!this.socket) {
      throw new Error('EngineClient not connected.');
    }
    const guard = this.batchAutomationsGuard();
    if (!guard.ok) {
      return guard;
    }
    const data = encodeBatchUpdateAutomations(entries);
    return this.sendRaw(CMD_BATCH_UPDATE_AUTOMATIONS, data);
  }

  /**
   * Delete an automation definition by channel name.
   */
  async deleteAutomation(
    name: string,
    canSend?: () => boolean,
  ): Promise<{ ok: boolean; message: string }> {
    const data = encodeNameCommand(CMD_DELETE_AUTOMATION, name);
    const { response } = await this.sendRawWithTransport(
      CMD_DELETE_AUTOMATION,
      data,
      canSend,
      'The automation owner is no longer current.',
    );
    return response;
  }

  /**
   * Enable an automation definition.
   */
  async enableAutomation(name: string): Promise<{ ok: boolean; message: string }> {
    const data = encodeNameCommand(CMD_ENABLE_AUTOMATION, name);
    return this.sendRaw(CMD_ENABLE_AUTOMATION, data);
  }

  /**
   * Disable an automation definition.
   */
  async disableAutomation(name: string): Promise<{ ok: boolean; message: string }> {
    const data = encodeNameCommand(CMD_DISABLE_AUTOMATION, name);
    return this.sendRaw(CMD_DISABLE_AUTOMATION, data);
  }

  /**
   * List all current automation definitions.
   */
  async listAutomations(): Promise<{ ok: boolean; entries: AutomationListEntry[] }> {
    const data = encodeNoPayloadCommand(CMD_LIST_AUTOMATION);
    const resp = await this.sendRaw(CMD_LIST_AUTOMATION, data);
    if (resp.ok) {
      const entries = decodeAutomationList(resp.payload);
      return { ok: true, entries };
    }
    return { ok: false, entries: [] };
  }

  /**
   * Clear all automation definitions.
   */
  async clearAutomations(): Promise<{ ok: boolean; message: string }> {
    const data = encodeNoPayloadCommand(CMD_CLEAR_AUTOMATION);
    return this.sendRaw(CMD_CLEAR_AUTOMATION, data);
  }

  private async consumeStateEvents(): Promise<void> {
    if (!this.subscriber) {
      return;
    }

    try {
      for await (const message of this.subscriber) {
        if (this.subscriptionClosed) {
          return;
        }

        const [topicFrame, payloadFrame] = message as Buffer[];
        if (!topicFrame || !payloadFrame) {
          continue;
        }

        const topic = topicFrame.toString('utf-8');
        if (topic === ENGINE_STATE_TOPIC) {
          const snapshot = decodeEngineStatePayload(payloadFrame);
          for (const listener of this.stateListeners) {
            try {
              listener(snapshot);
            } catch (error: unknown) {
              console.warn(
                `[EngineClient] engine.state listener failed: ${error instanceof Error ? error.message : String(error)}`,
              );
            }
          }
        } else if (topic === ENGINE_METERS_TOPIC) {
          try {
            const frame = decodeMeterFrame(payloadFrame);
            for (const listener of this.meterListeners) {
              try {
                listener(frame);
              } catch (error: unknown) {
                console.warn(
                  `[EngineClient] engine.meters listener failed: ${error instanceof Error ? error.message : String(error)}`,
                );
              }
            }
          } catch (error: unknown) {
            console.warn(
              `[EngineClient] Failed to decode meter frame: ${error instanceof Error ? error.message : String(error)}`,
            );
          }
        }
      }
    } catch (error) {
      if (!this.subscriptionClosed) {
        throw error;
      }
    }
  }
}

function derivePubEndpoint(endpoint: string): string {
  const match = endpoint.match(/^(tcp:\/\/[^:]+:)(\d+)$/);
  if (!match) {
    throw new Error(`Cannot derive pub endpoint from unsupported endpoint: ${endpoint}`);
  }

  const port = Number(match[2]);
  if (!Number.isFinite(port)) {
    throw new Error(`Cannot derive pub endpoint from endpoint: ${endpoint}`);
  }

  return `${match[1]}${port + 1}`;
}
