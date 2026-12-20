import { classifyLibraryPayload, parseRawXmlDocument, readResourceXml } from '@blue/data';
import type { UnifiedLibraryServiceDelegate } from '../../packages/blue-app/src/main/blueshare/service';
import type { UnifiedLibraryRepositoryClient } from '../../packages/blue-app/src/main/unified-library/repository-client';
import {
  createLibraryServiceError,
  type LibraryResult,
} from '../../packages/blue-app/src/shared/unified-library';

function failure(
  code: 'invalid-request' | 'validation-failed',
  message: string,
): LibraryResult<never> {
  return { ok: false, error: createLibraryServiceError(code, message, false) };
}

// The desktop service uses these same shared resource loaders and repository
// operations. A host delegate never accepts XML or project keys from a dialog.
export function shareRepository(
  client: UnifiedLibraryRepositoryClient,
): UnifiedLibraryServiceDelegate {
  return {
    async capturePublishSource({ key, expectedRevision }) {
      if (key.scope !== 'user' || key.libraryType === 'udo') {
        return failure('invalid-request', 'Only supported user library items can be published.');
      }
      const kind = key.libraryType;
      const captured = await client
        .capturePublishSource(key.nodeId, expectedRevision)
        .catch(() => null);
      if (!captured || captured.node.libraryType !== kind) {
        return failure('invalid-request', 'The requested library item or revision is unavailable.');
      }
      const { payload, node } = captured;
      const xml = payload.payloadXml;
      if (payload.supportStatus !== 'supported' || Buffer.byteLength(xml) > 2 * 1024 * 1024) {
        return failure(
          'invalid-request',
          'Publication requires a supported library item of at most 2 MiB.',
        );
      }
      const loaded = readResourceXml(kind, xml, { kind, label: node.displayName });
      if (!loaded.ok) {
        return failure('validation-failed', 'The stored resource XML could not be validated.');
      }
      const resource = loaded.value;
      const description =
        'getComment' in resource
          ? (resource.getComment() ?? '')
          : 'getComments' in resource
            ? (resource.getComments() ?? '')
            : 'getCommentText' in resource && typeof resource.getCommentText === 'function'
              ? (resource.getCommentText() ?? '')
              : '';
      const blueType =
        kind === 'effect'
          ? null
          : (parseRawXmlDocument(xml).root.attributes.type ?? payload.objectType).trim();
      if (blueType === '') return failure('invalid-request', 'The resource has no Blue type.');
      return {
        ok: true,
        value: {
          key,
          revision: node.revision,
          displayName: node.displayName,
          blueType,
          description,
          xml,
        },
      };
    },

    async importStandaloneResource(kind, xml, remoteId, remoteName) {
      if (kind === 'udo') return failure('invalid-request', 'Blue Share does not import UDOs.');
      const source = { kind, label: `${kind}/${remoteId}/${remoteName}` };
      const loaded = readResourceXml(kind, xml, source);
      if (!loaded.ok) {
        return failure('validation-failed', 'The downloaded resource XML could not be validated.');
      }
      const payload = classifyLibraryPayload(kind, parseRawXmlDocument(xml).root, source);
      if (payload.supportStatus !== 'supported') {
        return failure('validation-failed', 'The downloaded resource type is unsupported.');
      }
      const displayName = payload.embeddedName?.trim() || remoteName.trim();
      // The worker inserts the folder, payload and item and advances its
      // content revision in one transaction.
      const before = await client.getSnapshot();
      const { item, folder } = await client.importResource({
        libraryType: kind,
        displayName,
        payload: {
          embeddedName: payload.embeddedName,
          objectType: payload.objectType,
          supportStatus: payload.supportStatus,
          supportReasonCode: payload.supportReasonCode,
          supportMessage: payload.supportMessage,
          payloadXml: xml,
          rawHash: payload.rawHash,
          canonicalContentHash: payload.canonicalContentHash,
          serializerRevision: '1',
          preview: payload.preview,
          dependencies: payload.dependencies,
          metadataRevision: 1,
        },
      });
      // An unavailable refresh must not turn a committed insert into a retry.
      // As in Electron, report a lower bound and invalidate the browser.
      const { contentRevision } = await client.getSnapshot().catch(() => ({
        contentRevision: before.contentRevision + 1,
      }));
      return {
        ok: true,
        value: {
          contentRevision,
          affectedNodes: [
            {
              key: { scope: 'user', libraryType: kind, nodeId: item.id },
              nodeId: item.id,
              parentId: folder.id,
              libraryType: kind,
              scope: 'user',
              nodeKind: 'item',
              displayName: item.displayName,
              breadcrumb: ['User Library', folder.displayName, item.displayName],
              hasChildren: false,
              revision: item.revision,
              supportStatus: payload.supportStatus,
              objectType: payload.objectType,
            },
          ],
        },
      };
    },
  };
}
