import type { MeterBindingMapPayload, MeterFramePayload } from '../../shared/meter-types';
import { formatPeakDb } from '../components/workbench/panels/mixer/meter-profiles';

export interface MeterDisplayState {
  readonly barLevels: readonly number[]; // in dBFS (-Infinity to +6 dBFS)
  readonly peakHoldLevels: readonly number[]; // in dBFS (decaying peak markers)
  readonly heldSamplePeaks: readonly number[]; // in dBFS (indefinite held sample peaks)
  readonly maxHeldSamplePeak: number; // maximum finite held sample peak across outputs, or -Infinity
  readonly numericPeak: string; // derived formatted peak string: '-inf' or 'X.X'
  readonly clipFlags: readonly boolean[];
  readonly nchnls: number;
}

export interface MeterCanvasState {
  readonly barLevels: readonly number[];
  readonly peakHoldLevels: readonly number[];
  readonly clipFlags: readonly boolean[];
  readonly nchnls: number;
}

export const DECAY_RATE_DB_PER_SEC = 20.0;
export const PEAK_HOLD_DURATION_SEC = 1.0;
export const CLIP_LATCH_DURATION_SEC = 2.0;
export const MIN_DB = -60.0;
export const MAX_DB = 6.0;
export const CLIP_THRESHOLD_DB = 0.0;
export const LINEAR_AMP_FLOOR = 1e-5;

export function ampToDb(amp: number): number {
  if (!Number.isFinite(amp) || amp <= LINEAR_AMP_FLOOR) {
    return -Infinity;
  }
  return 20 * Math.log10(amp);
}

interface StripInternalState {
  stripId: string;
  incarnation?: string;
  nchnls: number;
  barLevels: number[];
  peakHoldLevels: number[];
  heldSamplePeaks: number[];
  clipFlags: boolean[];
  targetRms: number[];
  targetPeak: number[];
  peakHoldTimers: number[];
  clipTimers: number[];
  canvasState: MeterCanvasState;
  displayState: MeterDisplayState | null;
}

export class MeterStore {
  private csdKeyToStripId = new Map<string, string>();
  private strips = new Map<string, StripInternalState>();
  private uniqueStrips: StripInternalState[] = [];
  private lastSequence = 0;
  private lastUpdateTime = 0;
  private bindingRevision?: number;
  private latestBindingRevision = 0;
  private acceptFrames = true;
  private unsubs: Array<() => void> = [];
  private bindingListeners: Array<() => void> = [];
  private stripListeners = new Map<string, Set<() => void>>();
  private canvasWakeListeners = new Map<string, Set<() => void>>();

  constructor() {
    this.reset();
  }

  /**
   * Non-React subscription used by MeterCanvas to wake a parked
   * requestAnimationFrame loop when new telemetry arrives or meter state is
   * cleared/reset, without triggering React component re-renders (FR-013).
   */
  subscribeCanvasWake(stripId: string, listener: () => void): () => void {
    let set = this.canvasWakeListeners.get(stripId);
    if (!set) {
      set = new Set();
      this.canvasWakeListeners.set(stripId, set);
    }
    set.add(listener);
    return () => {
      set!.delete(listener);
      if (set!.size === 0) {
        this.canvasWakeListeners.delete(stripId);
      }
    };
  }

  private notifyCanvasWake(stripId: string): void {
    const set = this.canvasWakeListeners.get(stripId);
    if (set) {
      for (const listener of set) {
        try {
          listener();
        } catch {
          // Safe listener dispatch
        }
      }
    }
  }

  private notifyAllCanvasWake(): void {
    for (const set of this.canvasWakeListeners.values()) {
      for (const listener of set) {
        try {
          listener();
        } catch {
          // Safe listener dispatch
        }
      }
    }
  }

  subscribeStrip(stripId: string, listener: () => void): () => void {
    let set = this.stripListeners.get(stripId);
    if (!set) {
      set = new Set();
      this.stripListeners.set(stripId, set);
    }
    set.add(listener);
    return () => {
      set!.delete(listener);
      if (set!.size === 0) {
        this.stripListeners.delete(stripId);
      }
    };
  }

  notifyStrip(stripId: string): void {
    const set = this.stripListeners.get(stripId);
    if (set) {
      for (const listener of set) {
        try {
          listener();
        } catch {
          // Safe listener dispatch
        }
      }
    }
  }

  onBindingMapChange(cb: () => void): () => void {
    this.bindingListeners.push(cb);
    return () => {
      this.bindingListeners = this.bindingListeners.filter((l) => l !== cb);
    };
  }

  init(): () => void {
    const win =
      typeof window !== 'undefined'
        ? (window as unknown as {
            blueAPI?: {
              onMeterBindingMap?: (cb: (map: MeterBindingMapPayload) => void) => () => void;
              onMeterFrame?: (cb: (frame: MeterFramePayload) => void) => () => void;
              onMeterReset?: (cb: () => void) => () => void;
            };
          })
        : undefined;

    if (win?.blueAPI) {
      if (win.blueAPI.onMeterBindingMap) {
        this.unsubs.push(
          win.blueAPI.onMeterBindingMap((map: MeterBindingMapPayload) => {
            this.setBindingMap(map);
          }),
        );
      }
      if (win.blueAPI.onMeterFrame) {
        this.unsubs.push(
          win.blueAPI.onMeterFrame((frame: MeterFramePayload) => {
            this.processMeterFrame(frame);
          }),
        );
      }
      if (win.blueAPI.onMeterReset) {
        this.unsubs.push(
          win.blueAPI.onMeterReset(() => {
            this.reset();
          }),
        );
      }
    }

    return () => {
      this.dispose();
    };
  }

  dispose(): void {
    for (const unsub of this.unsubs) {
      try {
        unsub();
      } catch {
        // Safe disposal
      }
    }
    this.unsubs = [];
    this.reset();
  }

  setBindingMap(payload: MeterBindingMapPayload): void {
    const { bindingRevision } = payload;
    if (bindingRevision !== undefined) {
      if (bindingRevision <= this.latestBindingRevision) return;
      this.latestBindingRevision = bindingRevision;
    } else if (this.bindingRevision !== undefined && this.acceptFrames) {
      return;
    }
    this.bindingRevision = bindingRevision;
    this.acceptFrames = true;

    const observed = new Map(
      [...new Set([...this.stripListeners.keys(), ...this.canvasWakeListeners.keys()])].map(
        (id) => [id, this.strips.get(id)],
      ),
    );
    const retained = payload.retainExisting ? new Map(this.strips) : undefined;
    const previous = payload.retainExisting ? new Map(this.csdKeyToStripId) : undefined;
    this.csdKeyToStripId.clear();
    this.strips.clear();
    this.uniqueStrips = [];
    if (!retained) {
      this.lastSequence = 0;
      this.lastUpdateTime = 0;
    }

    const nchnls = payload.nchnls > 0 ? payload.nchnls : 2;

    for (const entry of payload.entries) {
      this.csdKeyToStripId.set(entry.csdKey, entry.stripId);
      const kept = retained?.get(entry.stripId);
      const sameOwner =
        entry.incarnation === undefined
          ? kept?.incarnation === undefined && previous?.get(entry.csdKey) === entry.stripId
          : kept?.incarnation === entry.incarnation;
      if (kept && kept.nchnls === nchnls && sameOwner) {
        this.strips.set(entry.stripId, kept);
        this.uniqueStrips.push(kept);
        continue;
      }

      const barLevels = Array.from({ length: nchnls }, () => -Infinity);
      const peakHoldLevels = Array.from({ length: nchnls }, () => -Infinity);
      const heldSamplePeaks = Array.from({ length: nchnls }, () => -Infinity);
      const clipFlags = Array.from({ length: nchnls }, () => false);

      const stripState: StripInternalState = {
        stripId: entry.stripId,
        incarnation: entry.incarnation,
        nchnls,
        barLevels,
        peakHoldLevels,
        heldSamplePeaks,
        clipFlags,
        targetRms: Array.from({ length: nchnls }, () => 0),
        targetPeak: Array.from({ length: nchnls }, () => 0),
        peakHoldTimers: Array.from({ length: nchnls }, () => 0),
        clipTimers: Array.from({ length: nchnls }, () => 0),
        canvasState: {
          barLevels,
          peakHoldLevels,
          clipFlags,
          nchnls,
        },
        displayState: null,
      };

      this.uniqueStrips.push(stripState);
      this.strips.set(entry.stripId, stripState);
    }

    for (const [id, before] of observed) {
      if (this.strips.get(id) !== before) {
        this.notifyStrip(id);
        this.notifyCanvasWake(id);
      }
    }
    for (const listener of this.bindingListeners) {
      try {
        listener();
      } catch {
        // Safe listener dispatch
      }
    }
  }

  processMeterFrame(payload: MeterFramePayload, nowMs = performance.now()): void {
    if (
      !this.acceptFrames ||
      payload.bindingRevision !== this.bindingRevision ||
      payload.sequence <= this.lastSequence
    ) {
      // Drop stale frames
      return;
    }
    this.lastSequence = payload.sequence;
    // Settle old ballistics before applying this frame's fresh hold timers.
    if (this.lastUpdateTime > 0) this.update(nowMs);

    let hasAnySignal = false;
    for (const channelReading of payload.channels) {
      const stripId = this.csdKeyToStripId.get(channelReading.csdKey);
      if (!stripId) continue;

      const strip = this.strips.get(stripId);
      if (!strip) continue;

      let stripChanged = false;
      let hasCanvasSignal = false;
      for (let ch = 0; ch < strip.nchnls; ch++) {
        let rawRms = channelReading.rms[ch] ?? 0;
        let rawPeak = channelReading.peak[ch] ?? 0;

        // Sanitize non-finite values
        if (!Number.isFinite(rawRms) || rawRms < 0) rawRms = 0;
        if (!Number.isFinite(rawPeak) || rawPeak < 0) rawPeak = 0;

        strip.targetRms[ch] = rawRms;
        strip.targetPeak[ch] = rawPeak;

        // Instantaneous attack
        const rmsDb = ampToDb(rawRms);
        if (rmsDb > -Infinity) hasCanvasSignal = true;
        if (rmsDb > strip.barLevels[ch]!) {
          strip.barLevels[ch] = rmsDb;
        }

        const peakDb = ampToDb(rawPeak);
        if (peakDb > -Infinity) hasCanvasSignal = true;
        if (peakDb > -Infinity && peakDb >= strip.peakHoldLevels[ch]!) {
          strip.peakHoldLevels[ch] = peakDb;
          strip.peakHoldTimers[ch] = PEAK_HOLD_DURATION_SEC;
        }

        if (peakDb > strip.heldSamplePeaks[ch]!) {
          strip.heldSamplePeaks[ch] = peakDb;
          stripChanged = true;
        }

        if (rawPeak >= 1.0 || peakDb >= CLIP_THRESHOLD_DB) {
          if (!strip.clipFlags[ch]) stripChanged = true;
          strip.clipFlags[ch] = true;
          strip.clipTimers[ch] = CLIP_LATCH_DURATION_SEC;
        }
      }
      if (stripChanged) {
        strip.displayState = null;
        this.notifyStrip(stripId);
      }
      if (hasCanvasSignal) {
        hasAnySignal = true;
        this.notifyCanvasWake(stripId);
      }
    }
    if (hasAnySignal && this.lastUpdateTime === 0) this.lastUpdateTime = nowMs;
  }

  update(nowMs = performance.now()): void {
    if (this.lastUpdateTime > 0 && nowMs <= this.lastUpdateTime) {
      return;
    }
    const dt = this.lastUpdateTime > 0 ? Math.max(0, (nowMs - this.lastUpdateTime) / 1000) : 0;
    this.lastUpdateTime = nowMs;

    if (dt <= 0) return;

    const silenceClampDb = -100.0;
    let anyActive = false;

    for (const strip of this.uniqueStrips) {
      let stripChanged = false;
      for (let ch = 0; ch < strip.nchnls; ch++) {
        const targetRmsDb = ampToDb(strip.targetRms[ch] ?? 0);

        // Decay bar level towards target RMS or -Infinity
        if (strip.barLevels[ch]! > targetRmsDb) {
          const nextBar = Math.max(targetRmsDb, strip.barLevels[ch]! - DECAY_RATE_DB_PER_SEC * dt);
          strip.barLevels[ch] =
            targetRmsDb === -Infinity && nextBar <= silenceClampDb ? -Infinity : nextBar;
        } else if (strip.barLevels[ch]! < targetRmsDb) {
          strip.barLevels[ch] = targetRmsDb;
        }

        // Peak hold: consume hold timer first, then decay with any remaining delta time
        let remainingDt = dt;
        if (strip.peakHoldTimers[ch]! > 0) {
          const holdConsumed = Math.min(strip.peakHoldTimers[ch]!, remainingDt);
          strip.peakHoldTimers[ch]! -= holdConsumed;
          remainingDt -= holdConsumed;
        }

        if (remainingDt > 0 && strip.peakHoldLevels[ch]! > targetRmsDb) {
          const nextPeakHold = Math.max(
            targetRmsDb,
            strip.peakHoldLevels[ch]! - DECAY_RATE_DB_PER_SEC * remainingDt,
          );
          strip.peakHoldLevels[ch] =
            targetRmsDb === -Infinity && nextPeakHold <= silenceClampDb ? -Infinity : nextPeakHold;
        }

        // Clip latch timer
        if (strip.clipTimers[ch]! > 0) {
          strip.clipTimers[ch]! -= dt;
          if (strip.clipTimers[ch]! <= 0) {
            strip.clipFlags[ch] = false;
            strip.clipTimers[ch] = 0;
            stripChanged = true;
          }
        }

        if (
          strip.barLevels[ch]! > silenceClampDb ||
          strip.peakHoldLevels[ch]! > silenceClampDb ||
          strip.peakHoldTimers[ch]! > 0 ||
          strip.clipTimers[ch]! > 0 ||
          strip.clipFlags[ch]
        ) {
          anyActive = true;
        }
      }
      if (stripChanged) {
        strip.displayState = null;
        this.notifyStrip(strip.stripId);
      }
    }

    if (!anyActive) {
      this.lastUpdateTime = 0;
    }
  }

  getCanvasStripState(stripId: string): MeterCanvasState | undefined {
    return this.strips.get(stripId)?.canvasState;
  }

  getStripState(stripId: string): MeterDisplayState | undefined {
    const strip = this.strips.get(stripId);
    if (!strip) return undefined;

    if (strip.displayState) {
      return strip.displayState;
    }

    let maxHeldSamplePeak = -Infinity;
    for (let ch = 0; ch < strip.nchnls; ch++) {
      const p = strip.heldSamplePeaks[ch]!;
      if (Number.isFinite(p) && p > maxHeldSamplePeak) {
        maxHeldSamplePeak = p;
      }
    }
    const numericPeak = formatPeakDb(maxHeldSamplePeak);

    strip.displayState = {
      barLevels: strip.barLevels,
      peakHoldLevels: strip.peakHoldLevels,
      heldSamplePeaks: strip.heldSamplePeaks,
      maxHeldSamplePeak,
      numericPeak,
      clipFlags: strip.clipFlags,
      nchnls: strip.nchnls,
    };
    return strip.displayState;
  }

  clearStrip(stripId: string): void {
    const strip = this.strips.get(stripId);
    if (!strip) return;

    for (let ch = 0; ch < strip.nchnls; ch++) {
      strip.heldSamplePeaks[ch] = -Infinity;
      strip.peakHoldLevels[ch] = -Infinity;
      strip.peakHoldTimers[ch] = 0;
      strip.clipFlags[ch] = false;
      strip.clipTimers[ch] = 0;
    }
    strip.displayState = null;
    this.notifyStrip(stripId);
    this.notifyCanvasWake(stripId);
  }

  clearAll(): void {
    for (const strip of this.uniqueStrips) {
      for (let ch = 0; ch < strip.nchnls; ch++) {
        strip.heldSamplePeaks[ch] = -Infinity;
        strip.peakHoldLevels[ch] = -Infinity;
        strip.peakHoldTimers[ch] = 0;
        strip.clipFlags[ch] = false;
        strip.clipTimers[ch] = 0;
      }
      strip.displayState = null;
      this.notifyStrip(strip.stripId);
      this.notifyCanvasWake(strip.stripId);
    }
  }

  getMaxHeldPeak(stripId: string): number {
    const strip = this.strips.get(stripId);
    if (!strip) return -Infinity;
    let maxPeak = -Infinity;
    for (let ch = 0; ch < strip.nchnls; ch++) {
      const p = strip.heldSamplePeaks[ch]!;
      if (Number.isFinite(p) && p > maxPeak) {
        maxPeak = p;
      }
    }
    return maxPeak;
  }

  getNumericPeak(stripId: string): string {
    return formatPeakDb(this.getMaxHeldPeak(stripId));
  }

  getIsClipped(stripId: string): boolean {
    const strip = this.strips.get(stripId);
    if (!strip) return false;
    for (let ch = 0; ch < strip.nchnls; ch++) {
      if (strip.clipFlags[ch]) return true;
    }
    return false;
  }

  clearClip(stripId: string, channelIndex?: number): void {
    const strip = this.strips.get(stripId);
    if (!strip) return;

    if (channelIndex !== undefined && channelIndex >= 0 && channelIndex < strip.nchnls) {
      strip.clipFlags[channelIndex] = false;
      strip.clipTimers[channelIndex] = 0;
      strip.displayState = null;
      this.notifyStrip(stripId);
      this.notifyCanvasWake(stripId);
    } else {
      this.clearStrip(stripId);
    }
  }

  getLastUpdateTime(): number {
    return this.lastUpdateTime;
  }

  reset(): void {
    if (this.bindingRevision !== undefined) this.acceptFrames = false;
    this.lastSequence = 0;
    this.lastUpdateTime = 0;
    for (const strip of this.uniqueStrips) {
      for (let ch = 0; ch < strip.nchnls; ch++) {
        strip.barLevels[ch] = -Infinity;
        strip.peakHoldLevels[ch] = -Infinity;
        strip.heldSamplePeaks[ch] = -Infinity;
        strip.clipFlags[ch] = false;
        strip.targetRms[ch] = 0;
        strip.targetPeak[ch] = 0;
        strip.peakHoldTimers[ch] = 0;
        strip.clipTimers[ch] = 0;
      }
      strip.displayState = null;
      this.notifyStrip(strip.stripId);
    }
    this.notifyAllCanvasWake();
  }
}

export const meterStore = new MeterStore();
