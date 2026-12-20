import { request as requestHttp } from 'node:http';
import { request as requestHttps } from 'node:https';
import {
  BlueShareTransport,
  DEFAULT_BLUESHARE_ORIGIN,
  DEFAULT_TIMEOUT_MS,
  MAX_RESPONSE_BYTES,
  type CustomRequestAdapter,
  type DetachedSession,
  type TransportResponse,
} from '../../packages/blue-app/src/main/blueshare/transport';

// The released helper has no runtime origin override. A fixture build may
// substitute a loopback server without exposing the production account.
declare const BLUE_SHARE_FIXTURE_ORIGIN: string | undefined;

function trustedOrigin(): string {
  if (typeof BLUE_SHARE_FIXTURE_ORIGIN === 'undefined') return DEFAULT_BLUESHARE_ORIGIN;
  const origin = new URL(BLUE_SHARE_FIXTURE_ORIGIN);
  if (origin.protocol !== 'http:' || origin.hostname !== '127.0.0.1') {
    throw new Error('Invalid Blue Share fixture origin');
  }
  return origin.origin;
}

type Cookie = { pair: string; path: string; secure: boolean; expires: number };

class CookieSession {
  private cookies = new Map<string, Cookie>();

  header(url: URL): string {
    const matches = [];
    for (const [key, cookie] of this.cookies) {
      if (cookie.expires <= Date.now()) {
        this.cookies.delete(key);
      } else if (
        (!cookie.secure || url.protocol === 'https:') &&
        (url.pathname === cookie.path ||
          url.pathname.startsWith(cookie.path.endsWith('/') ? cookie.path : cookie.path + '/'))
      ) {
        matches.push(cookie);
      }
    }
    return matches
      .sort((a, b) => b.path.length - a.path.length)
      .map((c) => c.pair)
      .join('; ');
  }

  update(url: URL, values: readonly string[]): void {
    for (const header of values) {
      if (header.length > 4096) continue;
      const [pair, ...parts] = header.split(';').map((part) => part.trim());
      const match =
        /^([!#$%&'*+.^_`|~\w-]+)=("[\x21\x23-\x2B\x2D-\x3A\x3C-\x5B\x5D-\x7E]*"|[\x21\x23-\x2B\x2D-\x3A\x3C-\x5B\x5D-\x7E]*)$/.exec(
          pair,
        );
      if (!match) continue;
      const name = match[1];
      const attributes = new Map(
        parts.map((part) => {
          const equals = part.indexOf('=');
          return equals < 0
            ? ([part.toLowerCase(), ''] as const)
            : ([
                part.slice(0, equals).trim().toLowerCase(),
                part.slice(equals + 1).trim(),
              ] as const);
        }),
      );
      // Only this first-party host can own session proof. The HTTP fixture
      // accepts ordinary host-only cookies, but never accepts Secure cookies.
      const secure = attributes.has('secure');
      if (attributes.has('domain') || (secure && url.protocol !== 'https:')) continue;
      const candidatePath = attributes.get('path');
      const path = candidatePath?.startsWith('/')
        ? candidatePath
        : url.pathname.slice(0, url.pathname.lastIndexOf('/')) || '/';
      if (
        (name.startsWith('__Secure-') && !secure) ||
        (name.startsWith('__Host-') && (!secure || candidatePath !== '/'))
      )
        continue;
      const maxAge = attributes.get('max-age');
      const expires =
        maxAge !== undefined && /^-?\d+$/.test(maxAge)
          ? Date.now() + Number(maxAge) * 1000
          : Date.parse(attributes.get('expires') ?? '');
      const key = name + ';' + path;
      if (!match[2] || expires <= Date.now()) {
        this.cookies.delete(key);
      } else if (this.cookies.has(key) || this.cookies.size < 64) {
        this.cookies.set(key, {
          pair,
          path,
          secure,
          expires: Number.isNaN(expires) ? Infinity : expires,
        });
      }
    }
  }
}

// Reuse the desktop transport's URL construction, request projection and
// response validation. The Node adapter has no pooled connections, redirects,
// file-backed cookies or fallback origins.
export class HostShareTransport extends BlueShareTransport {
  private readonly sessions: Map<string, CookieSession>;
  private detached: string | undefined;

  constructor() {
    const sessions = new Map<string, CookieSession>();
    const origin = trustedOrigin();
    super({
      origin,
      requestAdapter: async (options) => {
        const url = new URL(options.url);
        if (url.origin !== origin || !options.partitionName)
          throw new Error('Invalid request origin');
        let session = sessions.get(options.partitionName);
        if (!session) {
          session = new CookieSession();
          sessions.set(options.partitionName, session);
        }
        return send(url, session, options);
      },
    });
    this.sessions = sessions;
  }

  override rotateSession(): void {
    this.sessions.delete(this.getPartitionName());
    this.clearDetached();
    super.rotateSession();
  }

  override detachSession(): DetachedSession {
    this.clearDetached();
    const session = super.detachSession();
    this.detached = session.partitionName;
    return session;
  }

  clearDetached(): void {
    if (this.detached) this.sessions.delete(this.detached);
    this.detached = undefined;
  }

  override shutdown(): void {
    this.sessions.clear();
    this.detached = undefined;
    super.shutdown();
  }
}

async function send(
  url: URL,
  session: CookieSession,
  options: Parameters<CustomRequestAdapter>[0],
): Promise<TransportResponse> {
  const timeout = AbortSignal.timeout(
    Math.min(DEFAULT_TIMEOUT_MS, options.timeoutMs ?? DEFAULT_TIMEOUT_MS),
  );
  const signal = options.signal ? AbortSignal.any([timeout, options.signal]) : timeout;
  signal.throwIfAborted();
  const cookie = session.header(url);
  const start = url.protocol === 'https:' ? requestHttps : requestHttp;
  return new Promise((resolve, reject) => {
    const request = start(
      url,
      {
        agent: false,
        rejectUnauthorized: true,
        method: options.method,
        signal,
        headers: {
          ...options.headers,
          'Cache-Control': 'no-store',
          'Accept-Encoding': 'identity',
          ...(cookie ? { Cookie: cookie } : {}),
          ...(options.body === undefined
            ? {}
            : { 'Content-Length': Buffer.byteLength(options.body) }),
        },
      },
      (response) => {
        let length = 0;
        const chunks: Buffer[] = [];
        const status = response.statusCode ?? 0;
        response.on('error', reject);
        response.on('data', (chunk: Buffer) => {
          length += chunk.length;
          if (length > MAX_RESPONSE_BYTES) {
            request.destroy(new Error('Blue Share response too large'));
            return;
          }
          chunks.push(chunk);
        });
        response.on('end', () => {
          try {
            signal.throwIfAborted();
            const body = new TextDecoder('utf-8', { fatal: true }).decode(Buffer.concat(chunks));
            if (status >= 200 && status < 300)
              session.update(url, response.headers['set-cookie'] ?? []);
            const retryAfter = response.headers['retry-after'];
            resolve({
              status,
              headers: typeof retryAfter === 'string' ? { 'retry-after': retryAfter } : {},
              body,
            });
          } catch (error) {
            reject(error);
          }
        });
      },
    );
    request.on('error', reject);
    request.end(options.body);
  });
}
