import { Request } from 'zeromq';
import {
  JAVA_RUNTIME_METHODS,
  type ClojureEvalParams,
  type ClojureEvalResult,
  type ClojureEvalScoreObjectParams,
  type ClojureEvalScoreObjectResult,
  type ClojureReinitializeResult,
  type JavaRuntimeHealthResult,
  type JythonEvalInstrumentParams,
  type JythonEvalInstrumentResult,
  type JythonEvalObjectBuilderParams,
  type JythonEvalObjectBuilderResult,
  type JythonEvalScoreObjectParams,
  type JythonEvalScoreObjectResult,
  type JythonEvalScriptParams,
  type JythonEvalScriptResult,
  type JythonImportCheckParams,
  type JythonImportCheckResult,
  type JythonProcessNoteListParams,
  type JythonProcessNoteListResult,
  type JythonReinitializeResult,
  type JavaRuntimeRequestEnvelope,
  type JavaRuntimeResponseEnvelope,
  type JavaRuntimeSessionInitParams,
  type JavaRuntimeSessionInitResult,
  type JavaRuntimeShutdownResult,
  createJavaRuntimeRequest,
  decodeJavaRuntimeResponse,
  encodeJavaRuntimeRequest,
} from './java-runtime-protocol';

const JYTHON_SCORE_EVALUATION_TIMEOUT_MS = 30_000;

export interface JavaRuntimeClientOptions {
  endpoint: string;
  eventEndpoint?: string;
  timeout?: number;
  authToken: string;
  onTransportFailure?: () => void;
}

export interface JavaRuntimeRequestOptions {
  timeout?: number;
}

class JavaRuntimeRequestError extends Error {
  readonly code: string;
  readonly details?: Record<string, unknown>;

  constructor(code: string, message: string, details?: Record<string, unknown>) {
    super(message);
    this.name = 'JavaRuntimeRequestError';
    this.code = code;
    this.details = details;
  }
}

function createFailureEnvelope<TResult>(
  error: JavaRuntimeRequestError,
): JavaRuntimeResponseEnvelope<TResult> {
  return {
    id: null,
    ok: false,
    error: {
      code: error.code,
      message: error.message,
      ...(error.details ? { details: error.details } : {}),
    },
    stdout: '',
    stderr: '',
    elapsedMs: 0,
  };
}

export class JavaRuntimeClient {
  private socket: Request | null = null;
  private readonly endpoint: string;
  private readonly timeout: number;
  private readonly authToken: string;
  private readonly onTransportFailure?: () => void;
  private requestQueue: Promise<unknown> = Promise.resolve();
  private requestIndex = 0;
  private lifetimeGeneration = 1;
  private isDisconnected = false;

  constructor(options: JavaRuntimeClientOptions) {
    this.endpoint = options.endpoint;
    this.timeout = options.timeout ?? 5000;
    this.authToken = options.authToken;
    this.onTransportFailure = options.onTransportFailure;
  }

  async connect(): Promise<void> {
    if (this.isDisconnected) {
      this.isDisconnected = false;
      this.lifetimeGeneration += 1;
    }
    this.ensureRequestSocket();
  }

  async disconnect(): Promise<void> {
    this.isDisconnected = true;
    this.lifetimeGeneration += 1;
    this.requestQueue = Promise.resolve();
    this.resetRequestSocket();
  }

  health(): Promise<JavaRuntimeResponseEnvelope<JavaRuntimeHealthResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.HEALTH, {});
  }

  initSession(
    params: JavaRuntimeSessionInitParams,
  ): Promise<JavaRuntimeResponseEnvelope<JavaRuntimeSessionInitResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.INIT_SESSION, params);
  }

  evaluateClojure(
    params: ClojureEvalParams,
    options?: JavaRuntimeRequestOptions,
  ): Promise<JavaRuntimeResponseEnvelope<ClojureEvalResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.EVAL_CLOJURE, params, options);
  }

  evaluateClojureScoreObject(
    params: ClojureEvalScoreObjectParams,
  ): Promise<JavaRuntimeResponseEnvelope<ClojureEvalScoreObjectResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.EVAL_CLOJURE_SCORE_OBJECT, params);
  }

  reinitializeClojure(): Promise<JavaRuntimeResponseEnvelope<ClojureReinitializeResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.REINITIALIZE_CLOJURE, {});
  }

  jythonImportCheck(
    params: JythonImportCheckParams,
  ): Promise<JavaRuntimeResponseEnvelope<JythonImportCheckResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.JYTHON_IMPORT_CHECK, params);
  }

  evaluateJythonScript(
    params: JythonEvalScriptParams,
    options?: JavaRuntimeRequestOptions,
  ): Promise<JavaRuntimeResponseEnvelope<JythonEvalScriptResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.JYTHON_EVAL_SCRIPT, params, options);
  }

  evaluateJythonScoreObject(
    params: JythonEvalScoreObjectParams,
  ): Promise<JavaRuntimeResponseEnvelope<JythonEvalScoreObjectResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.JYTHON_EVAL_SCORE_OBJECT, params, {
      timeout: Math.max(this.timeout, JYTHON_SCORE_EVALUATION_TIMEOUT_MS),
    });
  }

  evaluateJythonObjectBuilder(
    params: JythonEvalObjectBuilderParams,
  ): Promise<JavaRuntimeResponseEnvelope<JythonEvalObjectBuilderResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.JYTHON_EVAL_OBJECT_BUILDER, params, {
      timeout: Math.max(this.timeout, JYTHON_SCORE_EVALUATION_TIMEOUT_MS),
    });
  }

  evaluateJythonInstrument(
    params: JythonEvalInstrumentParams,
  ): Promise<JavaRuntimeResponseEnvelope<JythonEvalInstrumentResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.JYTHON_EVAL_INSTRUMENT, params);
  }

  processJythonNoteList(
    params: JythonProcessNoteListParams,
  ): Promise<JavaRuntimeResponseEnvelope<JythonProcessNoteListResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.JYTHON_PROCESS_NOTE_LIST, params);
  }

  reinitializeJython(): Promise<JavaRuntimeResponseEnvelope<JythonReinitializeResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.REINITIALIZE_JYTHON, {});
  }

  shutdown(): Promise<JavaRuntimeResponseEnvelope<JavaRuntimeShutdownResult>> {
    return this.sendRequest(JAVA_RUNTIME_METHODS.SHUTDOWN, {});
  }

  private async sendRequest<TResult, TParams extends Record<string, unknown>>(
    method: JavaRuntimeRequestEnvelope<TParams>['method'],
    params: TParams,
    options?: JavaRuntimeRequestOptions,
  ): Promise<JavaRuntimeResponseEnvelope<TResult>> {
    const requestGeneration = this.lifetimeGeneration;

    const operation = this.requestQueue.then(async () => {
      if (this.isDisconnected || this.lifetimeGeneration !== requestGeneration) {
        throw new JavaRuntimeRequestError(
          'CLIENT_DISCONNECTED',
          'Java runtime client has been disconnected',
        );
      }

      const socket = this.ensureRequestSocket();
      const timeout = options?.timeout ?? this.timeout;
      socket.sendTimeout = timeout;
      socket.receiveTimeout = timeout;
      const id = `req-${++this.requestIndex}`;
      const request = createJavaRuntimeRequest(id, method, this.authToken, params);

      let response: Buffer;
      try {
        await socket.send(encodeJavaRuntimeRequest(request));
        [response] = (await socket.receive()) as [Buffer];
      } catch (error) {
        const message =
          error instanceof Error && 'code' in error && error.code === 'EAGAIN'
            ? `Java runtime request timed out after ${timeout / 1000} seconds (${method}).`
            : error instanceof Error
              ? error.message
              : String(error);
        throw new JavaRuntimeRequestError('TRANSPORT_ERROR', message);
      }

      if (this.isDisconnected || this.lifetimeGeneration !== requestGeneration) {
        throw new JavaRuntimeRequestError(
          'CLIENT_DISCONNECTED',
          'Java runtime client has been disconnected',
        );
      }

      let decoded: JavaRuntimeResponseEnvelope<TResult>;
      try {
        decoded = decodeJavaRuntimeResponse<TResult>(response);
      } catch (error) {
        throw new JavaRuntimeRequestError(
          'INVALID_RESPONSE_PAYLOAD',
          error instanceof Error ? error.message : String(error),
        );
      }

      if (decoded.id !== null && decoded.id !== id) {
        throw new JavaRuntimeRequestError(
          'RESPONSE_ID_MISMATCH',
          `Java runtime response id mismatch: expected ${id}, got ${decoded.id}`,
          {
            expectedId: id,
            receivedId: decoded.id,
          },
        );
      }

      return decoded;
    });

    this.requestQueue = operation.then(
      () => undefined,
      () => undefined,
    );

    try {
      return await operation;
    } catch (error) {
      if (error instanceof JavaRuntimeRequestError) {
        // Only reset the socket and fire onTransportFailure if this error belongs to the current generation
        // and client has not been explicitly disconnected.
        if (!this.isDisconnected && this.lifetimeGeneration === requestGeneration) {
          this.resetRequestSocket();
          if (error.code === 'TRANSPORT_ERROR') {
            this.onTransportFailure?.();
          }
        }
        return createFailureEnvelope<TResult>(error);
      }
      throw error;
    }
  }

  private ensureRequestSocket(): Request {
    if (this.isDisconnected) {
      throw new JavaRuntimeRequestError(
        'CLIENT_DISCONNECTED',
        'Cannot create socket: Java runtime client is disconnected',
      );
    }

    if (!this.socket) {
      this.socket = new Request();
      this.socket.sendTimeout = this.timeout;
      this.socket.receiveTimeout = this.timeout;
      this.socket.linger = 0;
      this.socket.connect(this.endpoint);
    }

    return this.socket;
  }

  private resetRequestSocket(): void {
    if (!this.socket) {
      return;
    }

    this.socket.close();
    this.socket = null;
  }
}
