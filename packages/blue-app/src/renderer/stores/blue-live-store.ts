import { create } from 'zustand';
import type { AudioLayoutDiagnostic } from '../../shared/audio-layout';
import type { BlueLiveStatus, BlueLiveStatusSnapshot } from '../../shared/blue-live-status';

/**
 * Transient Manual Trigger feedback. This mirrors runtime-only status from the
 * main-owned trigger controller and never changes persistent enabled flags,
 * saved sets, or `.blue` XML.
 */
export interface BlueLiveTriggerFeedback {
  status: 'idle' | 'busy' | 'submitted' | 'empty' | 'error';
  message: string;
  /** Monotonic token so stale async completions do not overwrite newer feedback. */
  token: number;
}

interface BlueLiveState {
  status: BlueLiveStatus;
  running: boolean;
  message: string;
  sessionId: number;
  sequence?: string;
  repeatArmed: boolean;
  inputEpoch: string;
  projectRevision: number | null;
  layoutDiagnostic: AudioLayoutDiagnostic | null;
  initialized: boolean;
  trigger: BlueLiveTriggerFeedback;
}

interface BlueLiveActions {
  setStatusFromSnapshot: (snapshot: BlueLiveStatusSnapshot) => void;
  reset: () => void;
  setTriggerBusy: () => number;
  setTriggerResult: (status: Omit<BlueLiveTriggerFeedback, 'token'>) => void;
  clearTrigger: () => void;
}

type BlueLiveStore = BlueLiveState & BlueLiveActions;

const initialTrigger: BlueLiveTriggerFeedback = {
  status: 'idle',
  message: '',
  token: 0,
};

const initialState: BlueLiveState = {
  status: 'idle',
  running: false,
  message: '',
  sessionId: 0,
  repeatArmed: false,
  inputEpoch: '1',
  projectRevision: null,
  layoutDiagnostic: null,
  initialized: false,
  trigger: initialTrigger,
};

let triggerTokenCounter = 0;

export const useBlueLiveStore = create<BlueLiveStore>((set) => ({
  ...initialState,

  setStatusFromSnapshot: (snapshot) =>
    set((state) => {
      if (
        snapshot.sequence !== undefined &&
        state.sequence !== undefined &&
        (BigInt(snapshot.sequence) < BigInt(state.sequence) ||
          (state.initialized && snapshot.sequence === state.sequence))
      )
        return state;
      return {
        status: snapshot.status,
        running: snapshot.running,
        message: snapshot.message ?? '',
        sessionId: snapshot.sessionId,
        sequence: snapshot.sequence ?? state.sequence,
        repeatArmed: snapshot.repeatArmed ?? false,
        inputEpoch: snapshot.inputEpoch ?? '1',
        projectRevision: snapshot.projectRevision ?? null,
        layoutDiagnostic: snapshot.layoutDiagnostic ?? null,
        initialized: true,
        trigger:
          state.sessionId !== snapshot.sessionId ||
          state.inputEpoch !== (snapshot.inputEpoch ?? '1') ||
          (state.running && !snapshot.running)
            ? { ...initialTrigger, token: ++triggerTokenCounter }
            : state.trigger,
      };
    }),

  reset: () => set((state) => ({ ...initialState, sequence: state.sequence })),

  setTriggerBusy: () => {
    const token = ++triggerTokenCounter;
    set({ trigger: { status: 'busy', message: '', token } });
    return token;
  },

  setTriggerResult: (result) =>
    set(() => ({
      trigger: {
        ...result,
        token: ++triggerTokenCounter,
      },
    })),

  clearTrigger: () =>
    set(() => ({
      trigger: { ...initialTrigger, token: ++triggerTokenCounter },
    })),
}));
