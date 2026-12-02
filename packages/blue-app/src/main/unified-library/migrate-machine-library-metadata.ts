import { classifyLibraryPayload, parseRawXmlDocument, type RawXmlElement } from '@blue/data';
import type { DatabaseSync } from 'node:sqlite';

const legacyTypes = new Set([
  'Sound',
  'blue.soundObject.Sound',
  'ObjectBuilder',
  'blue.soundObject.ObjectBuilder',
]);

function containsLegacyMachine(node: RawXmlElement): boolean {
  return (
    (node.name === 'soundObject' && legacyTypes.has(node.attributes.type)) ||
    node.children.some(containsLegacyMachine)
  );
}

/** Updates the projections of supported legacy SoundObjects for database version 2. */
export function migrateMachineLibraryMetadata(database: DatabaseSync): void {
  const candidates = database.prepare(`
    SELECT payload.node_id
    FROM library_item_payloads AS payload
    JOIN library_nodes AS node ON node.id = payload.node_id
    WHERE node.library_type = 'soundObject' AND payload.support_status = 'supported'
  `);
  const readItem = database.prepare(`
    SELECT payload_xml, object_type, canonical_content_hash
    FROM library_item_payloads
    WHERE node_id = ?
  `);
  const updateItem = database.prepare(`
    UPDATE library_item_payloads
    SET object_type = ?, preview_json = ?, canonical_content_hash = ?,
        metadata_revision = metadata_revision + 1
    WHERE node_id = ?
  `);
  let changed = false;
  for (const { node_id } of candidates.all()) {
    const row = readItem.get(node_id)!;
    let root: RawXmlElement;
    try {
      root = parseRawXmlDocument(String(row.payload_xml)).root;
    } catch {
      // Keep rows with unreadable source XML intact.
      continue;
    }
    if (!containsLegacyMachine(root)) continue;

    const classified = classifyLibraryPayload('soundObject', root);
    if (classified.supportStatus !== 'supported') continue;
    if (
      classified.objectType === row.object_type &&
      classified.canonicalContentHash === row.canonical_content_hash
    )
      continue;

    updateItem.run(
      classified.objectType,
      JSON.stringify(classified.preview),
      classified.canonicalContentHash,
      node_id,
    );
    changed = true;
  }

  if (changed) {
    // Node revisions track authored changes and are also used to undo library imports.
    database
      .prepare(`
      UPDATE library_store_state
      SET content_revision = content_revision + 1, updated_at = ?
      WHERE singleton_id = 1
    `)
      .run(new Date().toISOString());
  }
}
