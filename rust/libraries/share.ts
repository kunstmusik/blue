import { BlueShareService } from '../../packages/blue-app/src/main/blueshare/service';
import type { UnifiedLibraryRepositoryClient } from '../../packages/blue-app/src/main/unified-library/repository-client';
import {
  isResourceKey,
  isResourceKind,
  MAX_RESOURCE_ID,
  type BlueShareError,
  type BlueShareResult,
  type ResourceKey,
  type ResourceKind,
} from '../../packages/blue-app/src/shared/blueshare';
import { shareRepository } from './share-repository';
import { HostShareTransport } from './share-transport';

function reject(code: string, message: string) {
  return { type: 'error', value: { code, message, outcome: 'rejected' } } as const;
}

function respond(type: string, value?: unknown) {
  return { type: 'response', value: value === undefined ? { type } : { type, value } } as const;
}

function response<T>(type: string, result: BlueShareResult<T>, value?: (result: T) => unknown) {
  if (result.ok) return respond(type, value ? value(result.value) : result.value);
  const { code, message, outcome, status, retryAfterSeconds }: BlueShareError = result.error;
  return { type: 'error', value: { code, message, outcome, status, retryAfterSeconds } } as const;
}

async function readResponse<T>(
  type: string,
  result: Promise<BlueShareResult<T>>,
  project?: (value: T) => unknown,
) {
  try {
    return response(type, await result, project);
  } catch {
    return reject('network_error', 'The Blue Share service could not be reached. Try again.');
  }
}

type Request = Record<string, unknown>;
function checkedRecord(value: unknown): Request {
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    throw new Error('Invalid Blue Share request.');
  }
  return value as Request;
}

function resourceId(value: unknown): number {
  if (
    typeof value !== 'number' ||
    !Number.isInteger(value) ||
    value < 1 ||
    value > MAX_RESOURCE_ID
  ) {
    throw new Error('Invalid Blue Share resource ID.');
  }
  return value;
}

function optionalId(value: unknown): number | null {
  return value === null ? null : resourceId(value);
}

function resourceKey(value: unknown): ResourceKey {
  if (!isResourceKey(value)) throw new Error('Invalid Blue Share key.');
  return value;
}

function resourceKind(value: unknown): ResourceKind {
  if (!isResourceKind(value)) throw new Error('Invalid Blue Share kind.');
  return value;
}

function string(value: unknown): string {
  if (typeof value !== 'string') throw new Error('Invalid Blue Share text.');
  return value;
}

export class Share {
  private readonly service: BlueShareService;
  private readonly transport = new HostShareTransport();
  private context: string | undefined;
  private opened = false;

  constructor(client: UnifiedLibraryRepositoryClient) {
    this.service = new BlueShareService({
      transport: this.transport,
      libraryService: shareRepository(client),
    });
  }

  async request(id: number, value: unknown) {
    const request = checkedRecord(value);
    if (request.type === 'open') {
      if (!this.context) {
        const opened = this.service.openDialog({ id: 1, isDestroyed: () => false });
        if (!opened.ok) return response('open', opened);
        this.context = opened.value.contextId;
      }
      this.opened = true;
      return respond('open', this.service.getAccountSnapshot());
    }
    if (!this.context || !this.opened) return reject('closed', 'The Blue Share dialog is closed.');
    const context = this.context;
    const requestId = String(id);

    switch (request.type) {
      case 'close':
        // Keep reconciliation and account ownership across modal openings.
        this.service.clearPublishSource(context, 1);
        this.opened = false;
        return respond('closed');
      case 'account':
        return response('account', await this.service.getAccount(context, 1));
      case 'signIn': {
        const result = await this.service.signIn(
          context,
          requestId,
          string(request.email),
          string(request.password),
          1,
        );
        if (!result.ok) this.transport.rotateSession();
        return response('account', result);
      }
      case 'signOut':
        try {
          return response('signedOut', await this.service.signOut(context, requestId, 1));
        } finally {
          this.transport.clearDetached();
        }
      case 'categories':
        return readResponse(
          'categories',
          this.service.getCategories(context, requestId, resourceKind(request.kind), 1),
        );
      case 'list':
        return readResponse(
          'page',
          this.service.listResources(
            context,
            requestId,
            resourceKind(request.kind),
            optionalId(request.categoryId),
            optionalId(request.beforeId),
            1,
          ),
        );
      case 'latest':
        return readResponse(
          'page',
          this.service.getLatest(context, requestId, resourceKind(request.kind), 1),
          ({ items }) => ({ items, nextBeforeId: null }),
        );
      case 'detail':
        return readResponse(
          'detail',
          this.service.getResource(context, requestId, resourceKey(request.key), 1),
        );
      case 'import':
        return response(
          'imported',
          await this.service.importResource(context, requestId, resourceKey(request.key), 1),
          ({ contentRevision, affectedNodes: [item] }) => ({
            contentRevision,
            nodeId: item.nodeId,
            displayName: item.displayName,
          }),
        );
      case 'prepare': {
        const { expectedRevision } = request;
        if (
          typeof expectedRevision !== 'number' ||
          !Number.isSafeInteger(expectedRevision) ||
          expectedRevision < 1
        ) {
          this.service.clearPublishSource(context, 1);
          return reject('invalid_revision', 'The expected library revision is invalid.');
        }
        return response(
          'prepared',
          await this.service.preparePublishSource(
            context,
            requestId,
            {
              scope: 'user',
              libraryType: resourceKind(request.kind),
              nodeId: string(request.nodeId),
            },
            expectedRevision,
            1,
          ),
        );
      }
      case 'reset':
        return response('reset', this.service.clearPublishSource(context, 1), () => undefined);
      case 'publish':
        return response(
          'published',
          await this.service.publishResource(
            context,
            requestId,
            string(request.sourceToken),
            resourceId(request.categoryId),
            string(request.name),
            request.description === null ? null : string(request.description),
            1,
          ),
          ({ xml: _xml, ...summary }) => summary,
        );
      case 'mine':
        return response(
          'page',
          await this.service.listMine(
            context,
            requestId,
            resourceKind(request.kind),
            optionalId(request.beforeId),
            1,
          ),
        );
      case 'remove':
        return response(
          'removed',
          await this.service.removeResource(context, requestId, resourceKey(request.key), 1),
        );
      default:
        throw new Error('Unknown Blue Share request.');
    }
  }

  dispose(): void {
    this.service.destroy();
    this.transport.shutdown();
  }
}
