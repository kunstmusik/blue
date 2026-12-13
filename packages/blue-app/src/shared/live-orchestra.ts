export const LIVE_ORCHESTRA_READ = 'live-orchestra:read';
export const LIVE_ORCHESTRA_STATUS = 'live-orchestra:status';
export const LIVE_ORCHESTRA_APPLY = 'live-orchestra:apply';

export interface LiveOrchestraOwner {
  readonly kind: 'arrangement' | 'track';
  readonly key: string;
}

interface LiveOrchestraVersion {
  readonly version: string;
  readonly label: string;
}

export interface LiveOrchestraReason {
  readonly code: string;
  readonly message: string;
}

const statusStates = [
  'audio-off',
  'inactive',
  'current',
  'edited',
  'preparing',
  'failed',
  'reopen-audio',
] as const;

export interface LiveOrchestraOwnerStatus {
  readonly owner: LiveOrchestraOwner;
  readonly publicId: string;
  readonly authored: LiveOrchestraVersion;
  /** SHA-256 of the editor body with normalized line endings, for cross-window settlement. */
  readonly authoredDigest?: string;
  /** Version available for future attacks. Earlier voices can still be releasing. */
  readonly accepted: LiveOrchestraVersion | null;
  readonly pendingCorrelation: string | null;
  readonly activity: boolean;
  readonly state: (typeof statusStates)[number];
  readonly reason?: LiveOrchestraReason;
  readonly outputReference?: string;
}

export interface LiveOrchestraStatusSnapshot {
  readonly documentId: string;
  readonly generation: string;
  readonly sequence: string;
  readonly owners: readonly LiveOrchestraOwnerStatus[];
}

export interface LiveOrchestraApplyRequest {
  readonly documentId: string;
  readonly generation: string;
  readonly owner: LiveOrchestraOwner;
  readonly expectedVersion: string;
  readonly correlation: string;
}

/** An accepted result acknowledges submission; status announces whether preparation takes effect. */
export type LiveOrchestraApplyResult =
  | { readonly status: 'accepted' | 'unchanged'; readonly correlation: string }
  | {
      readonly status: 'refused';
      readonly reason: LiveOrchestraReason;
      readonly correlation?: string;
    };

export type LiveOrchestraSenderBinding = 'project' | LiveOrchestraOwner | null;

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function isToken(value: unknown): value is string {
  return typeof value === 'string' && /^[A-Za-z0-9_.:-]{1,128}$/.test(value);
}

function isCounter(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    /^(?:0|[1-9]\d{0,19})$/.test(value) &&
    (value.length < 20 || value <= '18446744073709551615')
  );
}

function isDisplayText(value: unknown): value is string {
  return typeof value === 'string' && value.trim().length > 0;
}

function isOwner(value: unknown): value is LiveOrchestraOwner {
  return (
    isRecord(value) &&
    Object.keys(value).length === 2 &&
    (value.kind === 'arrangement' || value.kind === 'track') &&
    isToken(value.key)
  );
}

function isVersion(value: unknown): value is LiveOrchestraVersion {
  return (
    isRecord(value) &&
    Object.keys(value).length === 2 &&
    isCounter(value.version) &&
    isDisplayText(value.label)
  );
}

function isReason(value: unknown): value is LiveOrchestraReason {
  return (
    isRecord(value) &&
    Object.keys(value).length === 2 &&
    isToken(value.code) &&
    isDisplayText(value.message)
  );
}

export function isLiveOrchestraApplyRequest(value: unknown): value is LiveOrchestraApplyRequest {
  return (
    isRecord(value) &&
    Object.keys(value).length === 5 &&
    isToken(value.documentId) &&
    isCounter(value.generation) &&
    isOwner(value.owner) &&
    isCounter(value.expectedVersion) &&
    isToken(value.correlation)
  );
}

export function isLiveOrchestraApplyResult(value: unknown): value is LiveOrchestraApplyResult {
  if (!isRecord(value)) return false;
  if (value.status === 'accepted' || value.status === 'unchanged')
    return Object.keys(value).length === 2 && isToken(value.correlation);
  return (
    value.status === 'refused' &&
    Object.keys(value).length === (value.correlation === undefined ? 2 : 3) &&
    (value.correlation === undefined || isToken(value.correlation)) &&
    isReason(value.reason)
  );
}

function isOwnerStatus(value: unknown): value is LiveOrchestraOwnerStatus {
  return (
    isRecord(value) &&
    isOwner(value.owner) &&
    isDisplayText(value.publicId) &&
    isVersion(value.authored) &&
    (value.authoredDigest === undefined ||
      (typeof value.authoredDigest === 'string' && /^[0-9a-f]{64}$/.test(value.authoredDigest))) &&
    (value.accepted === null || isVersion(value.accepted)) &&
    (value.pendingCorrelation === null || isToken(value.pendingCorrelation)) &&
    typeof value.activity === 'boolean' &&
    statusStates.some((state) => state === value.state) &&
    (value.reason === undefined || isReason(value.reason)) &&
    (value.outputReference === undefined || isDisplayText(value.outputReference)) &&
    Object.keys(value).length ===
      7 +
        Number(value.authoredDigest !== undefined) +
        Number(value.reason !== undefined) +
        Number(value.outputReference !== undefined)
  );
}

export function isLiveOrchestraStatusSnapshot(
  value: unknown,
): value is LiveOrchestraStatusSnapshot {
  if (
    !isRecord(value) ||
    Object.keys(value).length !== 4 ||
    !isToken(value.documentId) ||
    !isCounter(value.generation) ||
    !isCounter(value.sequence) ||
    !Array.isArray(value.owners)
  )
    return false;

  const keys = new Set<string>();
  for (const status of value.owners) {
    if (!isOwnerStatus(status)) return false;
    const key = `${status.owner.kind}:${status.owner.key}`;
    if (keys.has(key)) return false;
    keys.add(key);
  }
  return true;
}

export function sameLiveOrchestraOwner(
  left: LiveOrchestraOwner,
  right: LiveOrchestraOwner,
): boolean {
  return left.kind === right.kind && left.key === right.key;
}

/** The binding is known from main's window registry and must never be accepted from a renderer. */
export function getLiveOrchestraSnapshotForBinding(
  snapshot: LiveOrchestraStatusSnapshot | null,
  binding: LiveOrchestraSenderBinding,
): LiveOrchestraStatusSnapshot | null {
  if (!snapshot || !binding) return null;
  if (binding === 'project') return snapshot;
  return {
    ...snapshot,
    owners: snapshot.owners.filter(({ owner }) => sameLiveOrchestraOwner(owner, binding)),
  };
}

/** Prevent an older read, generation, or document from replacing a newer subscription update. */
export function isNewerLiveOrchestraStatus(
  current: LiveOrchestraStatusSnapshot | null,
  incoming: LiveOrchestraStatusSnapshot,
  documentId: string,
): boolean {
  if (incoming.documentId !== documentId) return false;
  if (current?.documentId !== documentId) return true;
  if (incoming.generation !== current.generation)
    return BigInt(incoming.generation) > BigInt(current.generation);
  return BigInt(incoming.sequence) > BigInt(current.sequence);
}
