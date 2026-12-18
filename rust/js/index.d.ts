export interface ProjectBindings {
  Project: new () => {
    loadXml(xml: string, label: string, idPrefix: string): string;
    inspect(): string;
    scoreTimeline(): string;
    instrumentTargets(): string;
    scoreTargets(): string;
    transport(): string;
    applyTransport(input: string): string;
    revision(): number;
    patch(target: string | null, input: string): string;
    applyPatch(input: string): string;
    saveXml(): string;
    edit(input: string): string;
    toCSD(): string;
    toDiskCSD(): string;
    compileStep(disk: boolean, replies: string, pythonProcessor?: boolean): string;
    free(): void;
  };
}

export interface TransportPatch {
  document: string;
  revision: number;
  range: { start: number; end: number; looping: boolean };
}

export interface LoadReport {
  ok: boolean;
  diagnostics: {
    source: { kind: string; label: string };
    code: string;
    severity: 'warning' | 'error';
    path: string;
    member?: string;
    value?: string;
    message: string;
    recovery: string;
    line?: number;
    column?: number;
  }[];
}

export interface ProjectView {
  title: string;
  scoreText: string;
  instrumentText: string | null;
  arrangementId: string | null;
  parameterIds: [string, string, string, string, string];
}

export interface InstrumentTarget {
  id: string;
  arrangementId: string;
  name: string;
  kind: string;
  enabled: boolean;
  text: string | null;
}

export interface ScoreTarget {
  id: string;
  name: string;
  text: string;
}

export interface TimelineGroup {
  name: string;
  kind: 'poly' | 'tracks' | 'patterns';
  layers: TimelineLayer[];
}

export interface TimelineLayer {
  name: string;
  muted: boolean;
  solo: boolean;
  audioClipCount: number;
  objects: TimelineObject[];
}

export interface TimelineObject {
  name: string;
  kind: string;
  startBeat: number;
  durationBeats: number;
  color: number;
  target: string | null;
  layers: TimelineLayer[];
}

export interface ProjectPatch {
  document: string;
  revision: number;
  target: string | null;
  edit: ProjectEdit;
}

export interface ProjectEdit {
  title?: string | null;
  scoreText?: string | null;
  instrument?: { target: string; text: string } | null;
}

export interface HostNote {
  pfields: string[];
  subjectiveDuration: number;
  tied: boolean;
}

export type HostRequest =
  | { kind: 'pythonProcessor'; code: string; notes: HostNote[] }
  | { kind: 'audio'; path: string }
  | {
      kind: 'script';
      language: string;
      phase: string;
      code: string;
      duration: number;
      command: string | null;
    };
export type HostReply =
  | { kind: 'notes'; notes: HostNote[] }
  | { kind: 'audio'; path: string; channels: number; sampleRate: number; frames: number }
  | { kind: 'text'; text: string };

export interface HostSession {
  resolve(request: HostRequest, signal: AbortSignal): HostReply | Promise<HostReply>;
  dispose(): void | Promise<void>;
}

export interface CompileOptions {
  /** Only enable when the supplied session accepts Python note processing. */
  pythonProcessor?: boolean;
  disk?: boolean;
  signal?: AbortSignal;
  openSession?: (signal: AbortSignal) => HostSession | Promise<HostSession>;
}

export class BlueProject {
  constructor(bindings: ProjectBindings);
  load(xml: string, label: string, idPrefix: string): LoadReport;
  inspect(): ProjectView;
  scoreTimeline(): TimelineGroup[];
  instrumentTargets(): InstrumentTarget[];
  scoreTargets(): ScoreTarget[];
  revision(): number;
  patch(target: string | null, change: ProjectEdit): ProjectPatch;
  transport(): { patch: TransportPatch; markers: [string, number][]; scoreEnd: number };
  applyTransport(patch: TransportPatch): TransportPatch;
  applyPatch(patch: ProjectPatch): ProjectPatch;
  saveXml(): string;
  edit(change: ProjectEdit): ProjectEdit;
  compile(options?: CompileOptions): Promise<string>;
  close(): void;
}
