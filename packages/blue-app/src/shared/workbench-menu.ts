export type PanelMode = 'editor' | 'properties' | 'output' | 'repl';

export interface PanelDescriptor {
  id: string;
  title: string;
  mode: PanelMode;
  openAtStartup: boolean;
  /** The editor panel shown (active) when the default layout is built. */
  activeAtStartup?: boolean;
  position?: number;
  icon?: string;
  auxiliaryGroupId?: 'properties-main' | 'output-main';
  auxiliaryRailLabel?: string;
  /** Whether the panel may close through tab/window commands. Defaults to true. */
  isClosable?: boolean;
  /** Whether the panel may participate in Float. Defaults to true. */
  isFloatable?: boolean;
}

export const WORKBENCH_PANEL_REGISTRY: PanelDescriptor[] = [
  {
    id: 'ScoreTopComponent',
    title: 'Score',
    mode: 'editor',
    openAtStartup: true,
    activeAtStartup: true,
    icon: '♪',
  },
  {
    id: 'OrchestraTopComponent',
    title: 'Orchestra',
    mode: 'editor',
    openAtStartup: false,
    position: 200,
    icon: '🎻',
  },
  {
    id: 'GlobalOrchestraTopComponent',
    title: 'Global Orchestra',
    mode: 'editor',
    openAtStartup: false,
  },
  { id: 'GlobalScoreTopComponent', title: 'Global Score', mode: 'editor', openAtStartup: false },
  { id: 'TablesTopComponent', title: 'Tables', mode: 'editor', openAtStartup: false },
  {
    id: 'UserDefinedOpcodeTopComponent',
    title: 'UDOs',
    mode: 'editor',
    openAtStartup: false,
    position: 300,
  },
  {
    id: 'ProjectPropertiesTopComponent',
    title: 'Project Properties',
    mode: 'editor',
    openAtStartup: true,
  },
  {
    id: 'BlueLiveTopComponent',
    title: 'Blue Live',
    mode: 'editor',
    openAtStartup: false,
    position: 800,
    icon: '🔴',
  },
  { id: 'ClipsTopComponent', title: 'Clips', mode: 'editor', openAtStartup: false, position: 850 },
  {
    id: 'ScratchPadTopComponent',
    title: 'Scratch Pad',
    mode: 'properties',
    openAtStartup: false,
    auxiliaryGroupId: 'properties-main',
    auxiliaryRailLabel: 'Scratch Pad',
  },

  {
    id: 'SoundObjectPropertiesTopComponent',
    title: 'Score Object Properties',
    mode: 'properties',
    openAtStartup: false,
    auxiliaryGroupId: 'properties-main',
    auxiliaryRailLabel: 'Properties',
  },
  {
    id: 'LibrariesTopComponent',
    title: 'Libraries',
    mode: 'properties',
    openAtStartup: false,
    auxiliaryGroupId: 'properties-main',
    auxiliaryRailLabel: 'Libraries',
  },
  {
    id: 'SoundObjectLibraryTopComponent',
    title: 'Project SoundObjects',
    mode: 'properties',
    openAtStartup: false,
    auxiliaryGroupId: 'properties-main',
    auxiliaryRailLabel: 'SoundObjects',
  },
  {
    id: 'AudioFilePlayerTopComponent',
    title: 'Audio File Player',
    mode: 'properties',
    openAtStartup: false,
    auxiliaryGroupId: 'properties-main',
    auxiliaryRailLabel: 'Audio Player',
  },
  {
    id: 'SoundFontViewerTopComponent',
    title: 'SoundFont Viewer',
    mode: 'properties',
    openAtStartup: false,
    auxiliaryGroupId: 'properties-main',
    auxiliaryRailLabel: 'SoundFont Viewer',
  },
  {
    id: 'MarkersTopComponent',
    title: 'Markers',
    mode: 'properties',
    openAtStartup: false,
    auxiliaryGroupId: 'properties-main',
    auxiliaryRailLabel: 'Markers',
  },
  {
    id: 'UndoHistoryTopComponent',
    title: 'Undo History',
    mode: 'properties',
    openAtStartup: false,
    auxiliaryGroupId: 'properties-main',
    auxiliaryRailLabel: 'Undo History',
  },
  {
    id: 'MidiInputPanelTopComponent',
    title: 'MIDI Input',
    mode: 'properties',
    openAtStartup: false,
    auxiliaryGroupId: 'properties-main',
    auxiliaryRailLabel: 'MIDI Input',
  },

  {
    id: 'ScoreObjectEditorTopComponent',
    title: 'Score Object Editor',
    mode: 'output',
    openAtStartup: false,
    auxiliaryGroupId: 'output-main',
    auxiliaryRailLabel: 'Score Editor',
  },
  {
    id: 'MixerTopComponent',
    title: 'Mixer',
    mode: 'output',
    openAtStartup: true,
    position: 200,
    icon: '🎛',
    auxiliaryGroupId: 'output-main',
    auxiliaryRailLabel: 'Mixer',
  },
  {
    id: 'BlueFileManagerTopComponent',
    title: 'File Manager',
    mode: 'output',
    openAtStartup: false,
    auxiliaryGroupId: 'output-main',
    auxiliaryRailLabel: 'Files',
  },
  {
    id: 'VirtualKeyboardTopComponent',
    title: 'Virtual Keyboard',
    mode: 'output',
    openAtStartup: false,
    position: 800,
    icon: '🎹',
    auxiliaryGroupId: 'output-main',
    auxiliaryRailLabel: 'Virtual Keyboard',
  },
  {
    id: 'OutputTopComponent',
    title: 'Output',
    mode: 'output',
    openAtStartup: true,
    auxiliaryGroupId: 'output-main',
    auxiliaryRailLabel: 'Output',
  },

  {
    id: 'JavaScriptConsoleTopComponent',
    title: 'JavaScript Console',
    mode: 'repl',
    openAtStartup: false,
    auxiliaryGroupId: 'output-main',
    auxiliaryRailLabel: 'JS Console',
  },
  {
    id: 'JythonConsoleTopComponent',
    title: 'Python Console',
    mode: 'repl',
    openAtStartup: false,
    auxiliaryGroupId: 'output-main',
    auxiliaryRailLabel: 'Python Console',
  },
  {
    id: 'ClojureConsoleTopComponent',
    title: 'Clojure REPL',
    mode: 'repl',
    openAtStartup: false,
    auxiliaryGroupId: 'output-main',
    auxiliaryRailLabel: 'Clojure REPL',
  },
];

export const PANEL_MAP = new Map(WORKBENCH_PANEL_REGISTRY.map((panel) => [panel.id, panel]));

export type NativeMenuCommand =
  | { type: 'focus-panel'; panelId: string }
  | { type: 'close-floating-group'; panelId: string }
  | { type: 'reset-windows' }
  | { type: 'open-effects-library' }
  | { type: 'open-ftable-converter' }
  | { type: 'open-csoundrc-editor' }
  | { type: 'open-code-repository-editor' }
  | { type: 'open-blue-share' }
  | { type: 'open-midi-import' }
  | { type: 'toggle-follow-playback' }
  | { type: 'toggle-follow-playback-on-render-start' }
  | { type: 'set-follow-playback'; enabled: boolean }
  | { type: 'set-follow-playback-on-render-start'; enabled: boolean }
  | { type: 'set-playback-fps'; fps: number }
  | { type: 'toggle-loop-rendering' }
  | { type: 'add-marker' }
  | { type: 'navigate-next-marker' }
  | { type: 'navigate-previous-marker' }
  | { type: 'rewind-to-start' }
  | { type: 'render-stop-project' }
  | { type: 'generate-csd-to-screen' }
  | { type: 'generate-realtime-csd-to-screen' }
  | { type: 'generate-csd-to-disk' }
  | { type: 'render-to-disk'; action: 'render' | 'play' | 'open' }
  | { type: 'audition-score-objects' }
  | { type: 'edit-tempo-map' }
  | { type: 'edit-meter-map' }
  | { type: 'undo' }
  | { type: 'redo' }
  | { type: 'show-not-yet-implemented' };

export function getPanel(id: string): PanelDescriptor | undefined {
  return PANEL_MAP.get(id);
}

export function getPanelsByMode(mode: PanelMode): PanelDescriptor[] {
  return WORKBENCH_PANEL_REGISTRY.filter((panel) => panel.mode === mode);
}

export function getDefaultEditorPanels(): PanelDescriptor[] {
  return getPanelsByMode('editor').filter((panel) => panel.openAtStartup);
}

export function getDefaultActiveEditorPanel(): PanelDescriptor | undefined {
  return getPanelsByMode('editor').find((panel) => panel.activeAtStartup === true);
}

export function isAuxiliaryEligiblePanel(panelId: string): boolean {
  return PANEL_MAP.has(panelId);
}
