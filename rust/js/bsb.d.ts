export type BsbWidgetType =
  | 'group'
  | 'knob'
  | 'hSlider'
  | 'hSliderBank'
  | 'vSlider'
  | 'vSliderBank'
  | 'checkBox'
  | 'label'
  | 'dropdown'
  | 'subChannelDropdown'
  | 'fileSelector'
  | 'xyController'
  | 'lineObject'
  | 'textField'
  | 'value';
export type BsbGridStyle = 'NONE' | 'DOT' | 'LINE';
export interface BsbGrid {
  style: BsbGridStyle;
  width: number;
  height: number;
  snap: boolean;
}
export interface BsbPosition {
  widget: string;
  x: number;
  y: number;
}

export type BsbProperty =
  | {
      type:
        | 'comment'
        | 'label'
        | 'groupName'
        | 'resolution'
        | 'backgroundColor'
        | 'borderColor'
        | 'labelTextColor';
      value: string;
    }
  | {
      type:
        | 'titleEnabled'
        | 'labelEnabled'
        | 'valueDisplayEnabled'
        | 'randomizable'
        | 'stringChannelEnabled'
        | 'leadingZero'
        | 'relativeXValues'
        | 'locked'
        | 'automationAllowed';
      value: boolean;
    }
  | { type: 'separator'; value: BsbLineSeparator }
  | { type: 'gap' | 'fontSize' | 'sliderCount'; value: number }
  | { type: 'xMax'; value: number }
  | { type: 'range' | 'xRange' | 'yRange'; minimum: number; maximum: number }
  | { type: 'font'; family: string; size: number; style: number };

export type BsbPresetEdit =
  | { kind: 'addPreset'; parent: number[]; name: string; id: string }
  | { kind: 'addFolder'; parent: number[]; name: string }
  | { kind: 'update'; id: string }
  | { kind: 'synchronize' }
  | { kind: 'rename'; path: number[]; name: string }
  | { kind: 'move'; path: number[]; parent: number[]; index: number }
  | { kind: 'remove'; path: number[] }
  | { kind: 'import'; parent: number[]; xml: string; seed: string };

export interface BsbPresetNode {
  name: string;
  presetId: string | null;
  children: BsbPresetNode[];
}

export type BsbDesignEdit =
  | { type: 'presets'; edit: BsbPresetEdit }
  | { type: 'makeGroup'; widgets: string[]; group: string }
  | { type: 'breakGroup'; group: string }
  | {
      type: 'pasteWidgets';
      parent?: string | null;
      xml: string;
      seed: string;
      x: number;
      y: number;
    }
  | {
      type: 'addWidget';
      widget: string;
      parent?: string | null;
      kind: BsbWidgetType;
      x: number;
      y: number;
    }
  | { type: 'removeWidgets'; widgets: string[] }
  | { type: 'renameWidget'; widget: string; name: string }
  | { type: 'moveWidgets'; positions: BsbPosition[] }
  | {
      type: 'resizeFrom';
      widget: string;
      x: number;
      y: number;
      width?: number | null;
      height?: number | null;
    }
  | { type: 'resize'; widget: string; width?: number | null; height?: number | null }
  | ({ type: 'setGrid' } & BsbGrid)
  | { type: 'setProperty'; widget: string; property: BsbProperty };

export interface BsbInterface {
  grid: BsbGrid;
  widgets: BsbWidget[];
  channels: string[];
  presets: BsbPreset[];
  presetTree: BsbPresetNode | null;
  selectedPresetId: string | null;
  presetModified: boolean;
}

export interface BsbPreset {
  id: string;
  name: string;
  /** Folder labels followed by the preset name, in interface order. */
  path: string[];
}

export interface BsbWidget {
  id: string;
  name: string;
  x: number;
  y: number;
  comment: string;
  kind: BsbKind;
}

export type BsbKind =
  | {
      type: 'group';
      title: string;
      titleEnabled: boolean;
      width: number;
      height: number;
      backgroundColor: string;
      borderColor: string;
      labelTextColor: string;
      font: BsbFont;
      children: BsbWidget[];
    }
  | { type: 'label'; label: string; font: BsbFont }
  | {
      type: 'knob';
      min: number;
      max: number;
      value: number;
      width: number;
      label: string;
      labelEnabled: boolean;
      font: BsbFont;
      randomizable: boolean;
      valueDisplayEnabled: boolean;
      binding: BsbBinding;
    }
  | {
      type: 'slider';
      min: number;
      max: number;
      value: number;
      orientation: BsbOrientation;
      length: number;
      resolution: BsbResolution;
      randomizable: boolean;
      valueDisplayEnabled: boolean;
      binding: BsbBinding;
    }
  | {
      type: 'sliderBank';
      min: number;
      max: number;
      orientation: BsbOrientation;
      length: number;
      gap: number;
      resolution: BsbResolution;
      randomizable: boolean;
      valueDisplayEnabled: boolean;
      automationAllowed: boolean;
      parameterName: string;
      sliders: BsbBankSlider[];
    }
  | {
      type: 'xyController';
      xAxis: BsbAxis;
      yAxis: BsbAxis;
      width: number;
      height: number;
      randomizable: boolean;
      valueDisplayEnabled: boolean;
      parameterName: string;
    }
  | {
      type: 'dropdown';
      selectedIndex: number;
      fontSize: number;
      randomizable: boolean;
      items: BsbDropdownItem[];
      binding: BsbBinding;
    }
  | {
      type: 'checkBox';
      label: string;
      selected: boolean;
      randomizable: boolean;
      binding: BsbBinding;
    }
  | { type: 'value'; min: number; max: number; value: number; binding: BsbBinding }
  | { type: 'textField'; value: string; width: number; lock: BsbBindingLock | null }
  | {
      type: 'fileSelector';
      path: string;
      width: number;
      stringChannelEnabled: boolean;
      lock: BsbBindingLock | null;
    }
  | { type: 'subChannelDropdown'; channelOutput: string; lock: BsbBindingLock | null }
  | {
      type: 'lineObject';
      width: number;
      height: number;
      xMax: number;
      relativeXValues: boolean;
      leadingZero: boolean;
      locked: boolean;
      separator: BsbLineSeparator;
      lines: BsbLine[];
    };

export interface BsbFont {
  name: string;
  size: number;
  /** Java style bits (1 for bold and 2 for italic). */
  style: 0 | 1 | 2 | 3;
}

export type BsbOrientation = 'horizontal' | 'vertical';

export interface BsbResolution {
  text: string;
  value: number;
}

export interface BsbBinding {
  /** Resolved parameter name, or the candidate name when there is no binding. */
  name: string;
  parameterId: string | null;
  automationAllowed: boolean;
  automationEnabled: boolean;
  fixedValue: number | null;
  parameterResolution: number | null;
  lock: BsbBindingLock | null;
}

export type BsbBindingLock = 'ambiguous' | 'automated';

export interface BsbAxis {
  min: number;
  max: number;
  value: number;
  binding: BsbBinding;
}

export interface BsbBankSlider {
  id: string;
  name: string;
  x: number;
  y: number;
  comment: string;
  length: number;
  value: number;
  randomizable: boolean;
  valueDisplayEnabled: boolean;
  automationAllowed: boolean;
  parameterName: string;
  binding: BsbBinding;
}

export interface BsbDropdownItem {
  id: string;
  name: string;
  value: string;
}

export type BsbLineSeparator = 'space' | 'comma' | 'quote';

export interface BsbLine {
  name: string;
  min: number;
  max: number;
  color: number;
  rightBound: boolean;
  endPointsLinked: boolean;
  resolution: BsbResolution;
  points: [number, number][];
  lock: BsbBindingLock | null;
}
