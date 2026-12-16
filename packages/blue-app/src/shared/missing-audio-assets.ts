/**
 * Shared missing-audio-asset IPC and session contracts.
 *
 * Extends Java Blue's project-open AudioFile dependency check to Track clips
 * and Clips media. The main process sends unique unresolved paths to the
 * renderer and commits user-approved replacements through project history.
 */
import type { ProjectEditorSnapshot } from './project-editor';

export interface MissingAudioAssetRow {
  /** Stored audio path shown to the user as the missing original. */
  originalPath: string;
  /** Replacement path chosen by the user; empty until the user browses. */
  replacementPath: string;
}

export interface MissingAudioAssetsSession {
  /** Unique identifier for this missing-file session. */
  sessionId: string;
  /** Project session id captured when the scan ran; used for stale detection. */
  projectSessionId: number;
  /** Current project file path, if available. */
  projectFilePath: string | null;
  /** Unique unresolved audio rows, one per original path. */
  missingFiles: MissingAudioAssetRow[];
}

export interface MissingAudioAssetReplacement {
  originalPath: string;
  replacementPath: string;
}

export interface MissingAudioAssetsResolveRequest {
  sessionId: string;
  replacements: MissingAudioAssetReplacement[];
  /** One-use confirmation token returned when the history payload is oversized. */
  historyProposalToken?: string;
}

export interface MissingAudioHistoryOversizeProposal {
  token: string;
  estimatedBytes: number;
  limitBytes: number;
  explanation: string;
}

export interface MissingAudioAssetsResolveResult {
  ok: boolean;
  changed: boolean;
  stale?: boolean;
  error?: string;
  historyOversizeProposal?: MissingAudioHistoryOversizeProposal;
  project?: ProjectEditorSnapshot;
}

export interface MissingAudioAssetsChooseRequest {
  sessionId: string;
  originalPath: string;
  currentReplacementPath?: string;
}

export interface MissingAudioAssetsDismissRequest {
  sessionId: string;
}
