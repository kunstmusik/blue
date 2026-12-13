import type {
  MixerPannerParameterId,
  MixerRealtimeLevelResult,
  MixerRealtimeLevelUpdate,
  MixerRealtimePanResult,
  MixerRealtimePanUpdate,
  MixerRealtimeSendUpdate,
} from '../shared/project-editor/contract';
import {
  isMixerRealtimeLevelUpdate,
  isMixerRealtimePanUpdate,
  isMixerRealtimeSendUpdate,
} from '../shared/project-editor/contract';

export interface MixerGainPreviewChannel {
  getName(): string;
  getLevel(): number;
  getPan?(): number;
  getPanWidth?(): number;
  getDualPanLeft?(): number;
  getDualPanRight?(): number;
}

export interface MixerGainPreviewDeps {
  getCurrentDocumentId: () => string | null;
  getCurrentRevision: () => number;
  getCurrentSessionId?: () => number;
  getSendAmount?: (
    channelId: string,
    entryId: string,
  ) => { amount: number; automated: boolean } | undefined;
  getChannel: (channelId: string) => MixerGainPreviewChannel | null;
  getChannelOwnerKey: (channel: MixerGainPreviewChannel) => string;
  previewChannelValue: (args: {
    ownerKey?: string;
    parameterId?: string;
    channel?: string;
    value: number;
    gestureId?: string;
  }) => Promise<{ status: 'applied' | 'rejected'; message?: string }>;
  drainPreviews: (gestureId?: string) => Promise<void>;
  getActivePerformanceGenerations?: () => readonly number[];
}

interface ActiveGesture {
  senderId: number;
  documentId: string;
  channelId: string;
  gestureId: string;
  gestureSequence: number;
  baseRevision: number;
  parameterId: 'level' | MixerPannerParameterId | 'sendLevel';
  send?: { sessionId: number; entryId: string };
  terminal: boolean;
  activeGenerations?: readonly number[];
}

export class MixerGainPreviewAdapter {
  private readonly deps: MixerGainPreviewDeps;
  private readonly senderHighWaterSequences = new Map<number, number>();
  private readonly activeGestures = new Map<string, ActiveGesture>();
  private readonly closedGestureIds = new Set<string>();
  private documentId?: string | null;

  constructor(deps: MixerGainPreviewDeps) {
    this.deps = deps;
  }

  private markGestureClosed(gestureId: string): void {
    this.closedGestureIds.add(gestureId);
    if (this.closedGestureIds.size > 500) {
      const oldest = this.closedGestureIds.keys().next().value;
      if (oldest) {
        this.closedGestureIds.delete(oldest);
      }
    }
  }

  async handleUpdate(senderId: number, update: unknown): Promise<MixerRealtimeLevelResult> {
    return this.handleParameterUpdate(
      senderId,
      update,
      isMixerRealtimeLevelUpdate,
      'level',
      (channel) => channel.getLevel(),
    );
  }

  async handlePanUpdate(senderId: number, update: unknown): Promise<MixerRealtimePanResult> {
    const paramId: MixerPannerParameterId =
      typeof update === 'object' &&
      update !== null &&
      'parameterId' in update &&
      typeof (update as { parameterId?: unknown }).parameterId === 'string'
        ? (update as { parameterId: MixerPannerParameterId }).parameterId
        : 'pan';
    return this.handleParameterUpdate(
      senderId,
      update,
      isMixerRealtimePanUpdate,
      paramId,
      (channel) => {
        switch (paramId) {
          case 'panWidth':
            return channel.getPanWidth?.() ?? 1.0;
          case 'dualPanLeft':
            return channel.getDualPanLeft?.() ?? 0.0;
          case 'dualPanRight':
            return channel.getDualPanRight?.() ?? 1.0;
          case 'pan':
          default:
            return channel.getPan?.() ?? 0.5;
        }
      },
    );
  }

  async handleSendUpdate(senderId: number, update: unknown): Promise<MixerRealtimeLevelResult> {
    return this.handleParameterUpdate(senderId, update, isMixerRealtimeSendUpdate, 'sendLevel');
  }

  private generationsMatch(active: ActiveGesture): boolean {
    if (!active.activeGenerations || !this.deps.getActivePerformanceGenerations) return true;
    const generations = this.deps.getActivePerformanceGenerations();
    return (
      generations.length === active.activeGenerations.length &&
      generations.every((generation, index) => active.activeGenerations![index] === generation)
    );
  }

  private async completeObsoleteGesture(key: string, active: ActiveGesture): Promise<void> {
    active.terminal = true;
    this.markGestureClosed(active.gestureId);
    try {
      await this.deps.drainPreviews(active.gestureId);
    } finally {
      if (this.activeGestures.get(key) === active) this.activeGestures.delete(key);
    }
  }

  private async completeSendGesture(key: string, active: ActiveGesture): Promise<void> {
    active.terminal = true;
    this.markGestureClosed(active.gestureId);
    try {
      await this.deps.drainPreviews(active.gestureId);
      if (
        this.activeGestures.get(key) !== active ||
        this.deps.getCurrentDocumentId() !== active.documentId ||
        this.deps.getCurrentSessionId?.() !== active.send!.sessionId ||
        !this.generationsMatch(active)
      )
        return;
      const current = this.deps.getSendAmount?.(active.channelId, active.send!.entryId);
      if (!current || current.automated) return;
      await this.deps.previewChannelValue({
        ownerKey: `${active.channelId}:${active.send!.entryId}`,
        parameterId: 'sendLevel',
        value: current.amount,
      });
    } finally {
      if (this.activeGestures.get(key) === active) this.activeGestures.delete(key);
    }
  }

  private async handleParameterUpdate(
    senderId: number,
    update: unknown,
    isValidUpdate: (
      value: unknown,
    ) => value is MixerRealtimeLevelUpdate | MixerRealtimePanUpdate | MixerRealtimeSendUpdate,
    parameterId: ActiveGesture['parameterId'],
    readCurrentValue?: (channel: MixerGainPreviewChannel) => number,
  ): Promise<MixerRealtimeLevelResult | MixerRealtimePanResult> {
    if (!isValidUpdate(update)) {
      return { status: 'rejected', reason: 'Invalid payload shape' };
    }

    const currentDocId = this.deps.getCurrentDocumentId();
    if (currentDocId !== this.documentId) {
      this.onDocumentReplaced();
      this.documentId = currentDocId;
    }
    if (!currentDocId || currentDocId !== update.documentId) {
      return {
        status: 'rejected',
        reason: 'Document ID mismatch',
        revision: this.deps.getCurrentRevision(),
      };
    }

    const isSend = parameterId === 'sendLevel' && 'entryId' in update;
    const send = isSend ? { sessionId: update.sessionId, entryId: update.entryId } : undefined;
    if (send && this.deps.getCurrentSessionId?.() !== send.sessionId) {
      return {
        status: 'rejected',
        reason: 'Session ID mismatch',
        revision: this.deps.getCurrentRevision(),
      };
    }
    const sendValue = send ? this.deps.getSendAmount?.(update.channelId, send.entryId) : undefined;
    if (send && !sendValue && update.phase !== 'cancel') {
      return {
        status: 'rejected',
        reason: 'Send not found',
        revision: this.deps.getCurrentRevision(),
      };
    }
    const channel = this.deps.getChannel(update.channelId);
    if (!channel && !(send && update.phase === 'cancel')) {
      return {
        status: 'rejected',
        reason: 'Channel not found',
        revision: this.deps.getCurrentRevision(),
      };
    }

    if (this.closedGestureIds.has(update.gestureId)) {
      if (update.phase === 'preview') {
        return {
          status: 'rejected',
          reason: 'Gesture is already closed',
          revision: this.deps.getCurrentRevision(),
        };
      }
      return {
        status: 'applied',
        revision: this.deps.getCurrentRevision(),
      };
    }

    const highWater = this.senderHighWaterSequences.get(senderId) ?? -1;
    const gestureKey = JSON.stringify([update.channelId, parameterId, send?.entryId]);
    let active = this.activeGestures.get(gestureKey);
    if (active && !this.generationsMatch(active)) {
      // The replacement engine has its own startup values. Release this
      // gesture without writing an old preview or rollback into it.
      await this.completeObsoleteGesture(gestureKey, active);
      if (active.gestureId === update.gestureId) {
        return update.phase === 'cancel'
          ? { status: 'applied', revision: this.deps.getCurrentRevision() }
          : {
              status: 'rejected',
              reason: 'Performance generation changed',
              revision: this.deps.getCurrentRevision(),
            };
      }
      // A competing gesture or project change can arrive while the old
      // transport drains. Re-read all fences before taking ownership.
      return this.handleParameterUpdate(
        senderId,
        update,
        isValidUpdate,
        parameterId,
        readCurrentValue,
      );
    }

    if (active) {
      // Channel currently has an active gesture for this parameter
      if (active.senderId !== senderId || active.gestureId !== update.gestureId) {
        return {
          status: 'rejected',
          reason: 'Channel is controlled by another gesture',
          revision: this.deps.getCurrentRevision(),
        };
      }
      if (
        update.gestureSequence !== active.gestureSequence ||
        update.baseRevision !== active.baseRevision
      ) {
        return {
          status: 'rejected',
          reason: 'Sequence mismatch for active gesture',
          revision: this.deps.getCurrentRevision(),
        };
      }
    } else {
      // No active gesture on this channel parameter
      if (update.phase === 'preview') {
        if (update.gestureSequence <= highWater) {
          return {
            status: 'rejected',
            reason: 'Sequence is not monotonically increasing',
            revision: this.deps.getCurrentRevision(),
          };
        }
        if (this.deps.getCurrentRevision() !== update.baseRevision) {
          return {
            status: 'rejected',
            reason: 'Document revision changed',
            revision: this.deps.getCurrentRevision(),
          };
        }
        this.senderHighWaterSequences.set(senderId, update.gestureSequence);
        active = {
          senderId,
          documentId: update.documentId,
          channelId: update.channelId,
          gestureId: update.gestureId,
          gestureSequence: update.gestureSequence,
          baseRevision: update.baseRevision,
          parameterId,
          send,
          terminal: false,
          activeGenerations: this.deps.getActivePerformanceGenerations?.(),
        };
        this.activeGestures.set(gestureKey, active);
      } else {
        if (send && update.phase === 'cancel' && update.gestureSequence > highWater) {
          this.senderHighWaterSequences.set(senderId, update.gestureSequence);
          this.markGestureClosed(update.gestureId);
          return { status: 'applied', revision: this.deps.getCurrentRevision() };
        }
        // finish or cancel without active gesture
        if (update.gestureSequence <= highWater) {
          // Idempotent no-op for already released older sequence
          return {
            status: 'applied',
            revision: this.deps.getCurrentRevision(),
          };
        }
        return {
          status: 'rejected',
          reason: 'Gesture not found',
          revision: this.deps.getCurrentRevision(),
        };
      }
    }

    const currentRevision = this.deps.getCurrentRevision();

    // Check revision fence
    if (update.phase !== 'cancel' && currentRevision !== update.baseRevision) {
      return {
        status: 'rejected',
        reason: 'Document revision changed',
        revision: currentRevision,
      };
    }

    if (active.terminal) {
      if (update.phase === 'preview') {
        return {
          status: 'rejected',
          reason: 'Gesture is already closed',
          revision: currentRevision,
        };
      }
      return {
        status: 'applied',
        revision: currentRevision,
      };
    }

    if (update.phase === 'preview') {
      if (sendValue?.automated) return { status: 'applied', revision: currentRevision };
      const ownerKey = isSend
        ? `${update.channelId}:${update.entryId}`
        : this.deps.getChannelOwnerKey(channel!);
      const value = isSend
        ? update.amount
        : parameterId === 'level' && 'level' in update
          ? update.level
          : 'pan' in update
            ? update.pan
            : undefined;
      if (value === undefined) return { status: 'rejected', reason: 'Invalid value' };
      const ack = await this.deps.previewChannelValue({
        ownerKey,
        parameterId,
        value,
        gestureId: update.gestureId,
      });
      if (ack.status === 'rejected') {
        return {
          status: 'rejected',
          reason: ack.message ?? 'Runtime rejected preview',
          revision: currentRevision,
        };
      }
      return {
        status: 'applied',
        revision: currentRevision,
      };
    }

    if (send) {
      // Restore the document's value before releasing ownership. The history
      // commit follows finish and may be rejected by a competing document edit.
      await this.completeSendGesture(gestureKey, active);
      if (
        update.phase === 'finish' &&
        (this.deps.getCurrentDocumentId() !== update.documentId ||
          this.deps.getCurrentSessionId?.() !== send.sessionId ||
          this.deps.getCurrentRevision() !== active.baseRevision ||
          !this.generationsMatch(active))
      ) {
        return {
          status: 'rejected',
          reason: 'Project changed during finish',
          revision: this.deps.getCurrentRevision(),
        };
      }
      return { status: 'applied', revision: this.deps.getCurrentRevision() };
    }

    if (update.phase === 'finish') {
      active.terminal = true;
      this.activeGestures.delete(gestureKey);
      this.markGestureClosed(update.gestureId);
      await this.deps.drainPreviews(update.gestureId);
      if (this.deps.getCurrentDocumentId() !== update.documentId) {
        return {
          status: 'rejected',
          reason: 'Document replaced during finish',
          revision: this.deps.getCurrentRevision(),
        };
      }
      return {
        status: 'applied',
        revision: this.deps.getCurrentRevision(),
      };
    }

    // Phase: cancel
    active.terminal = true;
    this.activeGestures.delete(gestureKey);
    this.markGestureClosed(update.gestureId);
    await this.deps.drainPreviews(update.gestureId);
    if (this.deps.getCurrentDocumentId() === update.documentId) {
      const freshChannel = this.deps.getChannel(update.channelId);
      if (freshChannel && readCurrentValue) {
        const ownerKey = this.deps.getChannelOwnerKey(freshChannel);
        await this.deps.previewChannelValue({
          ownerKey,
          parameterId,
          value: readCurrentValue(freshChannel),
        });
      }
    }
    return {
      status: 'applied',
      revision: this.deps.getCurrentRevision(),
    };
  }

  onSenderDestroyed(senderId: number): void {
    for (const [key, active] of this.activeGestures.entries()) {
      if (active.senderId !== senderId || active.terminal) continue;
      if (active.send) {
        void this.completeSendGesture(key, active).catch((error) =>
          console.error('Could not restore the Send preview', error),
        );
      } else {
        this.activeGestures.delete(key);
      }
    }
    this.senderHighWaterSequences.delete(senderId);
  }

  onDocumentReplaced(): void {
    this.activeGestures.clear();
    this.closedGestureIds.clear();
  }
}
