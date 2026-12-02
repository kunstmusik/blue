import { XmlLoadContext, requireXmlValue, type XmlDiagnosticSink } from '../serialization/xml-load';
import { checkShape, parseXmlBoolean, readText } from '../utilities/xml';
/**
 * BlueSynthBuilder — instrument implementation with BSB widget system.
 * Mirrors the Java BlueSynthBuilder class.
 *
 * Generates CSD orchestra code from an instrumentText template
 * with `<objectName>` placeholders replaced by BSB widget values.
 */
import { Element } from '../serialization/xml-reader';
import { ObjRefSaveMap, ObjRefLoadMap } from '../serialization/obj-ref-map';
import { Instrument } from './instrument';
import { BSBCompilationUnit } from './blue-synth-builder/bsb-compilation-unit';
import { BSBGraphicInterface, GridSettingsData } from './blue-synth-builder/bsb-graphic-interface';
import { BSBGroup } from './blue-synth-builder/bsb-group';
import { BSBWidget } from './blue-synth-builder/bsb-widget';
import { Parameter } from '../automation/parameter';
import { clamp } from '../utilities/math-utils';
import { JavaDecimal, parseJavaDecimal, snapToResolutionJava } from '../automation/java-decimal';
import { BSBCheckBox } from './blue-synth-builder/bsb-check-box';
import { BSBHSlider } from './blue-synth-builder/bsb-hslider';
import { BSBXYController } from './blue-synth-builder/bsb-xy-controller';
import { StringChannel, BSBFileSelector } from './blue-synth-builder/bsb-file-selector';
import { BSBDropdown } from './blue-synth-builder/bsb-dropdown';
import { BSBKnob } from './blue-synth-builder/bsb-knob';
import { BSBLabel } from './blue-synth-builder/bsb-label';
import { BSBValue } from './blue-synth-builder/bsb-value';
import { BSBVSlider } from './blue-synth-builder/bsb-vslider';
import { OpcodeList } from '../opcodes/opcode-list';
import { PresetGroup } from './blue-synth-builder/preset-group';
import { OpcodeDefinition } from '../opcodes/opcode-definition';
import { UDOStyle } from '../opcodes/udo-style';
import {
  appendUserDefinedOpcodes,
  convertToClassic,
  convertToModern,
} from '../opcodes/udo-utilities';
import { ParameterList } from '../automation/parameter-list';
import { BSBHSliderBank } from './blue-synth-builder/bsb-hslider-bank';
import { BSBVSliderBank } from './blue-synth-builder/bsb-vslider-bank';
import { BSBLineObject, normalizeBsbLinePatch } from './blue-synth-builder/bsb-line-object';
import { replaceOpcodeNames } from '../utilities/text';
import { generatePrefixedUuid } from '../utilities/uuid';
import { collectBsbWidgets } from './blue-synth-builder/bsb-identity';
import type { CopyMode } from '../deep-copyable';

function parseUdoBlock(
  block: string,
  OpcodeDef: typeof OpcodeDefinition,
  style: typeof UDOStyle,
): OpcodeDefinition | null {
  const lines = block.split('\n').map((l) => l.trim());
  if (lines.length < 3) return null;
  const headerIdx = lines.findIndex((l) => l.startsWith('opcode '));
  if (headerIdx < 0) return null;
  const header = lines[headerIdx];
  const endIdx = lines.findIndex((l, i) => i > headerIdx && l.startsWith('endop'));
  const codeLines =
    endIdx > headerIdx ? lines.slice(headerIdx + 1, endIdx) : lines.slice(headerIdx + 1);

  const match = header.match(/^opcode\s+(\w+),\s*([^,]*),\s*(.*)$/);
  if (!match) return null;

  const udo = new OpcodeDef();
  udo.setName(match[1]);
  udo.setOutTypes(match[2].trim());
  udo.setInTypes(match[3].trim());
  udo.setStyle(style.MODERN);
  udo.setCode(codeLines.join('\n'));
  return udo;
}

interface BSBParameterSpec {
  name: string;
  fixedValue: number;
  minimum: number;
  maximum: number;
  resolution: JavaDecimal;
}

function parseRequiredDecimal(text: string): JavaDecimal {
  const result = parseJavaDecimal(text);
  if (!result.ok) throw new Error(`${result.code}: ${result.message}`);
  return result.value;
}

function rescaleValue(
  value: number,
  oldMinimum: number,
  oldMaximum: number,
  newMinimum: number,
  newMaximum: number,
  resolution: JavaDecimal,
): number {
  if (oldMaximum === oldMinimum) {
    return snapToResolutionJava(newMinimum, newMinimum, newMaximum, resolution);
  }

  const normalized = (value - oldMinimum) / (oldMaximum - oldMinimum);
  const nextValue = newMinimum + normalized * (newMaximum - newMinimum);
  return snapToResolutionJava(nextValue, newMinimum, newMaximum, resolution);
}

function getWidgetResolution(widget: BSBWidget): JavaDecimal {
  if (widget instanceof BSBHSlider || widget instanceof BSBVSlider) {
    return widget.resolutionDecimal;
  }

  if (widget instanceof BSBHSliderBank || widget instanceof BSBVSliderBank) {
    return widget.resolutionDecimal;
  }

  const result = parseJavaDecimal('-1');
  if (!result.ok) throw new Error('default BSB parameter resolution failed to parse');
  return result.value;
}

function rescaleScalarWidgetValue(
  widget: BSBWidget,
  oldMinimum: number,
  oldMaximum: number,
  newMinimum: number,
  newMaximum: number,
): void {
  const nextValue = rescaleValue(
    widget instanceof BSBValue ? widget.defaultValue : widget.value,
    oldMinimum,
    oldMaximum,
    newMinimum,
    newMaximum,
    getWidgetResolution(widget),
  );
  widget.setValue(nextValue);
}

function rescaleWidgetRangeMinimum(widget: BSBWidget, newMinimum: number): void {
  const oldMinimum = widget.minimum;
  const oldMaximum = widget.maximum;

  if (widget instanceof BSBHSliderBank || widget instanceof BSBVSliderBank) {
    widget.minimum = newMinimum;
    widget.syncSliderBounds();
    for (const slider of widget.sliders) {
      slider.setValue(
        rescaleValue(
          slider.value,
          oldMinimum,
          oldMaximum,
          newMinimum,
          oldMaximum,
          widget.resolutionDecimal,
        ),
      );
    }
    return;
  }

  widget.minimum = newMinimum;
  if (
    widget instanceof BSBKnob ||
    widget instanceof BSBHSlider ||
    widget instanceof BSBVSlider ||
    widget instanceof BSBValue
  ) {
    rescaleScalarWidgetValue(widget, oldMinimum, oldMaximum, newMinimum, oldMaximum);
  }
}

function rescaleWidgetRangeMaximum(widget: BSBWidget, newMaximum: number): void {
  const oldMinimum = widget.minimum;
  const oldMaximum = widget.maximum;

  if (widget instanceof BSBHSliderBank || widget instanceof BSBVSliderBank) {
    widget.maximum = newMaximum;
    widget.syncSliderBounds();
    for (const slider of widget.sliders) {
      slider.setValue(
        rescaleValue(
          slider.value,
          oldMinimum,
          oldMaximum,
          oldMinimum,
          newMaximum,
          widget.resolutionDecimal,
        ),
      );
    }
    return;
  }

  widget.maximum = newMaximum;
  if (
    widget instanceof BSBKnob ||
    widget instanceof BSBHSlider ||
    widget instanceof BSBVSlider ||
    widget instanceof BSBValue
  ) {
    rescaleScalarWidgetValue(widget, oldMinimum, oldMaximum, oldMinimum, newMaximum);
  }
}

function dropdownPresetReferenceKey(objectName: string, itemId: string): string {
  return `${objectName}\0${itemId}`;
}

function collectDuplicateDropdownItemIdMap(
  previousRoot: BSBGroup,
  duplicateRoot: BSBGroup,
): Map<string, string> {
  const previousDropdowns = collectBsbWidgets(previousRoot).filter(
    (widget): widget is BSBDropdown => widget instanceof BSBDropdown,
  );
  const duplicateDropdowns = collectBsbWidgets(duplicateRoot).filter(
    (widget): widget is BSBDropdown => widget instanceof BSBDropdown,
  );
  const itemIdMap = new Map<string, string>();

  for (let dropdownIndex = 0; dropdownIndex < previousDropdowns.length; dropdownIndex += 1) {
    const previousDropdown = previousDropdowns[dropdownIndex];
    const duplicateDropdown = duplicateDropdowns[dropdownIndex];
    if (!previousDropdown || !duplicateDropdown || !previousDropdown.objectName) {
      continue;
    }

    for (let itemIndex = 0; itemIndex < previousDropdown.dropdownItems.length; itemIndex += 1) {
      const previousId = previousDropdown.dropdownItems[itemIndex]?.uniqueId;
      const duplicateId = duplicateDropdown.dropdownItems[itemIndex]?.uniqueId;
      if (previousId && duplicateId && previousId !== duplicateId) {
        itemIdMap.set(
          dropdownPresetReferenceKey(previousDropdown.objectName, previousId),
          duplicateId,
        );
      }
    }
  }

  return itemIdMap;
}

function rewriteDuplicateDropdownPresetReferences(
  presetGroup: PresetGroup,
  itemIdMap: Map<string, string>,
): void {
  if (itemIdMap.size === 0) {
    return;
  }

  for (const preset of presetGroup.getPresets()) {
    const values = preset.getValuesMap();
    for (const [objectName, value] of values) {
      if (!value.startsWith('id:')) {
        continue;
      }
      const nextId = itemIdMap.get(dropdownPresetReferenceKey(objectName, value.substring(3)));
      if (nextId) {
        preset.setValue(objectName, `id:${nextId}`);
      }
    }
  }

  for (const group of presetGroup.getSubGroups()) {
    rewriteDuplicateDropdownPresetReferences(group, itemIdMap);
  }
}

export class BlueSynthBuilder extends Instrument {
  private _instrumentText = '';
  private _alwaysOnInstrumentText = '';
  private _globalOrc = '';
  private _globalSco = '';
  private _graphicInterface = new BSBGraphicInterface();
  private _parameters = new ParameterList();
  private _opcodeList = new OpcodeList();
  private _presetGroup: PresetGroup | null = null;
  private _udoReplacementValues: Map<string, string> | null = null;

  /** Creates a default blue synth builder or copies a supplied instance. The copy mode controls identity preservation. */
  constructor(other?: BlueSynthBuilder, mode: CopyMode = 'duplication') {
    super();
    if (other) {
      const previousRootGroup = other._graphicInterface.getRootGroup();
      this._name = other._name;
      this._enabled = other._enabled;
      this._comment = other._comment;
      this._instrumentText = other._instrumentText;
      this._alwaysOnInstrumentText = other._alwaysOnInstrumentText;
      this._globalOrc = other._globalOrc;
      this._globalSco = other._globalSco;
      this._editEnabled = other._editEnabled;
      this._opcodeList = new OpcodeList(other._opcodeList);
      this._graphicInterface = other._graphicInterface.deepCopy(mode);
      this._parameters = other._parameters.deepCopy(mode);
      if (other._presetGroup) {
        this._presetGroup = other._presetGroup.deepCopy(mode);
        if (mode !== 'history') {
          rewriteDuplicateDropdownPresetReferences(
            this._presetGroup,
            collectDuplicateDropdownItemIdMap(
              previousRootGroup,
              this._graphicInterface.getRootGroup(),
            ),
          );
        }
      }
    } else {
      this.setName('untitled');
    }

    this.syncParametersFromWidgets();
  }

  private _editEnabled = true;

  /** Returns the instrument text stored on the BlueSynthBuilder instrument. */
  getInstrumentText(): string {
    return this._instrumentText;
  }
  /** Sets the instrument text stored on the BlueSynthBuilder instrument. */
  setInstrumentText(text: string): void {
    this._instrumentText = text;
  }

  /** Returns the source for the optional always-on instrument. */
  getAlwaysOnInstrumentText(): string {
    return this._alwaysOnInstrumentText;
  }
  /** Replaces the source for the optional always-on instrument. */
  setAlwaysOnInstrumentText(text: string): void {
    this._alwaysOnInstrumentText = text;
  }

  /** Returns the project-wide Csound orchestra source contributed by the instrument. */
  getGlobalOrc(): string {
    return this._globalOrc;
  }
  /** Sets the project-wide Csound orchestra source contributed by the instrument. */
  setGlobalOrc(orc: string): void {
    this._globalOrc = orc;
  }

  /** Returns the project-wide Csound score source contributed by the instrument. */
  getGlobalSco(): string {
    return this._globalSco;
  }
  /** Sets the project-wide Csound score source contributed by the instrument. */
  setGlobalSco(sco: string): void {
    this._globalSco = sco;
  }

  /** Returns the editable BlueSynthBuilder graphics model. */
  getGraphicInterface(): BSBGraphicInterface {
    return this._graphicInterface;
  }
  /** Sets the editable BlueSynthBuilder graphics model. */
  setGraphicInterface(gi: BSBGraphicInterface): void {
    this._graphicInterface = gi;
    this.syncParametersFromWidgets();
  }

  /** Reports whether the BlueSynthBuilder instrument allows editing the graphic interface. */
  isEditEnabled(): boolean {
    return this._editEnabled;
  }
  /** Sets whether the BlueSynthBuilder interface can be edited. */
  setEditEnabled(enabled: boolean): void {
    this._editEnabled = enabled;
  }

  /**
   * Generate the instrument text with all BSB widget values substituted.
   * This is the core compilation step:
   * 1. Collect all widget values into a BSBCompilationUnit
   * 2. Replace all <objectName> tokens with their values
   *
   * @param parameters - Optional parameter list for automation variable lookup.
   *   If provided, widgets with matching parameterName use the parameter's
   *   compilationVarName instead of their raw value.
   */
  generateInstrument(parameters?: Parameter[]): string {
    if (!this._instrumentText) return '';

    return this.renderTextWithReplacements(this._instrumentText, parameters);
  }

  override generateAlwaysOnInstrument(): string | null {
    if (!this._alwaysOnInstrumentText || this._alwaysOnInstrumentText.trim().length === 0) {
      return null;
    }

    return this.renderTextWithReplacements(this._alwaysOnInstrumentText, this._parameters, true);
  }

  generateGlobalOrc(): string | null {
    if (!this._globalOrc) return null;
    return this.renderTextWithReplacements(this._globalOrc, this._parameters);
  }

  generateGlobalSco(): string | null {
    if (!this._globalSco) return null;
    return this.renderTextWithReplacements(this._globalSco, this._parameters);
  }

  /**
   * Get all automation parameters for this instrument.
   * Used by ParameterHelper to collect parameters from arrangement instruments.
   */
  getParameters(): Parameter[] {
    this.syncParametersFromWidgets();
    return [...this._parameters];
  }

  /** Iterates stored parameters for read-only inspection without synchronizing widgets or copying the list. */
  *iterateStoredParameters(): IterableIterator<Parameter> {
    yield* this._parameters;
  }

  private isParameterBackedWidget(widget: BSBWidget): boolean {
    return (
      widget instanceof BSBKnob ||
      widget instanceof BSBHSlider ||
      widget instanceof BSBVSlider ||
      widget instanceof BSBCheckBox ||
      widget instanceof BSBDropdown ||
      widget instanceof BSBValue ||
      widget instanceof BSBXYController ||
      widget instanceof BSBHSliderBank ||
      widget instanceof BSBVSliderBank
    );
  }

  private buildParameterSpecs(widget: BSBWidget): BSBParameterSpec[] {
    const objectName = widget.objectName.trim();
    if (!objectName) {
      return [];
    }

    if (widget instanceof BSBXYController) {
      return [
        {
          name: `${objectName}X`,
          fixedValue: widget.xValue,
          minimum: widget.xMin,
          maximum: widget.xMax,
          resolution: getWidgetResolution(widget),
        },
        {
          name: `${objectName}Y`,
          fixedValue: widget.yValue,
          minimum: widget.yMin,
          maximum: widget.yMax,
          resolution: getWidgetResolution(widget),
        },
      ];
    }

    if (widget instanceof BSBHSliderBank || widget instanceof BSBVSliderBank) {
      return widget.sliders.map((slider, index) => ({
        name: `${objectName}_${index}`,
        fixedValue: slider.value,
        minimum: widget.minimum,
        maximum: widget.maximum,
        resolution: widget.resolutionDecimal,
      }));
    }

    if (widget instanceof BSBCheckBox) {
      return [
        {
          name: objectName,
          fixedValue: widget.selected ? 1 : 0,
          minimum: 0,
          maximum: 1,
          resolution: parseRequiredDecimal('1'),
        },
      ];
    }

    if (widget instanceof BSBDropdown) {
      return [
        {
          name: objectName,
          fixedValue: widget.selectedIndex,
          minimum: 0,
          maximum: Math.max(0, widget.dropdownItems.length - 1),
          resolution: parseRequiredDecimal('1'),
        },
      ];
    }

    if (widget instanceof BSBHSlider || widget instanceof BSBVSlider) {
      return [
        {
          name: objectName,
          fixedValue: widget.value,
          minimum: widget.minimum,
          maximum: widget.maximum,
          resolution: widget.resolutionDecimal,
        },
      ];
    }

    if (widget instanceof BSBKnob || widget instanceof BSBValue) {
      const fixedValue = widget instanceof BSBValue ? widget.defaultValue : widget.value;
      return [
        {
          name: objectName,
          fixedValue,
          minimum: widget.minimum,
          maximum: widget.maximum,
          resolution: parseRequiredDecimal('-1'),
        },
      ];
    }

    return [];
  }

  /**
   * Java AutomatableBSBObject.updateParameter(RESOLUTION) parity: a widget
   * resolution property edit explicitly pushes the new value to the backing
   * parameters, since syncParametersFromWidgets no longer overwrites the
   * resolution of existing parameters.
   */
  private pushWidgetResolutionToParameters(
    widget: BSBHSlider | BSBVSlider | BSBHSliderBank | BSBVSliderBank,
  ): void {
    const objectName = widget.objectName.trim();
    if (!objectName) {
      return;
    }

    const parameterNames =
      widget instanceof BSBHSliderBank || widget instanceof BSBVSliderBank
        ? widget.sliders.map((_, index) => `${objectName}_${index}`)
        : [objectName];
    const text = widget.getResolutionText();
    for (const name of parameterNames) {
      const parameter = this._parameters.find((candidate) => candidate.getName() === name);
      if (parameter) {
        parameter.setResolutionText(text);
      }
    }
  }

  private syncParametersFromWidgets(): void {
    const existingByName = new Map<string, Parameter>();
    for (const parameter of this._parameters) {
      existingByName.set(parameter.getName(), parameter);
    }

    const seenNames = new Set<string>();

    const visit = (widget: BSBWidget): void => {
      if (widget instanceof BSBGroup) {
        for (const child of widget.getChildren()) {
          visit(child);
        }
        return;
      }

      if (!this.isParameterBackedWidget(widget)) {
        return;
      }

      const specs = this.buildParameterSpecs(widget);
      if (specs.length === 0) {
        return;
      }

      const hasAutomatedParameter = specs.some((spec) =>
        existingByName.get(spec.name)?.isAutomationEnabled(),
      );
      if (!widget.automationAllowed && !hasAutomatedParameter) {
        return;
      }

      if (hasAutomatedParameter && !widget.automationAllowed) {
        widget.automationAllowed = true;
      }

      for (const spec of specs) {
        if (seenNames.has(spec.name)) {
          continue;
        }

        if (!existingByName.has(spec.name)) {
          const created = new Parameter();
          created.setName(spec.name);
          created.setMinimum(spec.minimum);
          created.setMaximum(spec.maximum);
          created.setResolutionDecimal(spec.resolution);
          created.setFixedValue(spec.fixedValue);
          this._parameters.push(created);
        }
        seenNames.add(spec.name);
      }
    };

    visit(this._graphicInterface.getRootGroup());
  }

  private renameParametersForWidget(
    widget: BSBWidget,
    oldObjectName: string,
    previousNames: string[],
  ): void {
    const previousName = oldObjectName.trim();
    const nextName = widget.objectName.trim();
    if (!previousName || !nextName || previousName === nextName) return;

    const otherNames = new Set(
      this.parameterNamesForWidget(this._graphicInterface.getRootGroup(), widget),
    );
    const currentNames = new Set(this.parameterNamesForWidget(widget));
    for (const from of previousNames) {
      const to = nextName + from.slice(previousName.length);
      if (otherNames.has(from) || !currentNames.has(to)) continue;
      const parameter = this._parameters.find((candidate) => candidate.getName() === from);
      if (parameter) parameter.setName(to);
    }
  }

  /**
   * Get all string channels from BSBFileSelector widgets.
   * Used by CSD generation to collect string channel init statements.
   */
  getStringChannels(): StringChannel[] {
    return this._collectStringChannels(this._graphicInterface.getRootGroup());
  }

  /**
   * Get the opcode list (UDOs) for this instrument.
   */
  getOpcodeList(): OpcodeList {
    return this._opcodeList;
  }

  /** Sets the collection of user-defined Csound opcodes. */
  setOpcodeList(opcodeList: OpcodeList): void {
    this._opcodeList = opcodeList;
  }

  override generateUserDefinedOpcodes(udoList: unknown): void {
    if (!(udoList instanceof OpcodeList)) {
      return;
    }

    this._udoReplacementValues = appendUserDefinedOpcodes(this._opcodeList, udoList);
  }

  /** Formats the current user-defined opcode definitions as Csound source. */
  getOpcodeListText(): string {
    return this._opcodeList.toString();
  }

  /** Parses and replaces the instrument's user-defined opcodes from source text. */
  setOpcodeListText(text: string): void {
    const lines = text.split('\n');
    const newList = new OpcodeList();
    let current: string[] = [];
    for (const line of lines) {
      const trimmed = line.trim();
      if (
        trimmed.startsWith('opcode') &&
        trimmed.includes(',') &&
        !current.some((l) => l.trim().startsWith('opcode'))
      ) {
        if (current.length > 0) {
          const udo = parseUdoBlock(current.join('\n'), OpcodeDefinition, UDOStyle);
          if (udo) newList.addOpcode(udo);
        }
        current = [line];
      } else {
        current.push(line);
      }
    }
    if (current.length > 0) {
      const udo = parseUdoBlock(current.join('\n'), OpcodeDefinition, UDOStyle);
      if (udo) newList.addOpcode(udo);
    }
    this._opcodeList = newList;
  }

  /**
   * Get all UDO definitions as a structured array.
   */
  getUdoList(): OpcodeDefinition[] {
    return this._opcodeList.getOpcodes();
  }

  /**
   * Add a new UDO at the specified index (or append if index is out of bounds).
   */
  addUdo(index?: number, definition?: OpcodeDefinition): boolean {
    const udo = definition ?? new OpcodeDefinition();
    if (index === undefined || index < 0 || index > this._opcodeList.size()) {
      this._opcodeList.addOpcode(udo);
    } else {
      this._opcodeList.addOpcodeAt(index, udo);
    }
    return true;
  }

  /**
   * Remove the UDO at the specified index.
   */
  removeUdo(index: number): boolean {
    const result = this._opcodeList.removeOpcodeAt(index);
    if (result) {
    }
    return result;
  }

  /**
   * Update a UDO at the specified index with partial properties.
   */
  updateUdo(
    index: number,
    patch: Partial<{
      name: string;
      style: UDOStyle;
      outTypes: string;
      inTypes: string;
      inputArguments: string;
      code: string;
      comments: string;
    }>,
  ): boolean {
    const udo = this._opcodeList.getOpcode(index);
    if (!udo) return false;

    if (patch.name !== undefined) udo.setName(patch.name);
    if (patch.style !== undefined) udo.setStyle(patch.style);
    if (patch.outTypes !== undefined) udo.setOutTypes(patch.outTypes);
    if (patch.inTypes !== undefined) udo.setInTypes(patch.inTypes);
    if (patch.inputArguments !== undefined) udo.setInputArguments(patch.inputArguments);
    if (patch.code !== undefined) udo.setCode(patch.code);
    if (patch.comments !== undefined) udo.setComments(patch.comments);

    return true;
  }

  /**
   * Reorder a UDO from one index to another.
   */
  reorderUdo(fromIndex: number, toIndex: number): boolean {
    if (fromIndex === toIndex) return true;
    const udo = this._opcodeList.getOpcode(fromIndex);
    if (!udo) return false;

    this._opcodeList.removeOpcodeAt(fromIndex);
    this._opcodeList.addOpcodeAt(toIndex, udo);
    return true;
  }

  /** Converts the UDO at a zero-based index to the requested syntax. Returns false if there is no UDO at that index. */
  convertUdoStyle(index: number, style: UDOStyle): boolean {
    const udo = this._opcodeList.getOpcode(index);
    if (!udo) return false;

    if (style === UDOStyle.MODERN) {
      convertToModern(udo);
    } else {
      convertToClassic(udo);
    }

    return true;
  }

  /** Returns the preset hierarchy. */
  getPresetGroup(): PresetGroup | null {
    return this._presetGroup;
  }

  /** Sets the preset hierarchy. */
  setPresetGroup(group: PresetGroup | null): void {
    this._presetGroup = group;
  }

  /** Applies the stored values from the preset with the given ID. Returns false if the preset cannot be found. */
  applyPreset(presetUniqueId: string): boolean {
    if (!this._presetGroup) return false;
    const preset = this._presetGroup.findPresetByUniqueId(presetUniqueId);
    if (!preset) return false;

    const valuesMap = preset.getValuesMap();
    const visit = (widgets: BSBWidget[]): void => {
      for (const widget of widgets) {
        const val = valuesMap.get(widget.objectName);
        if (val !== undefined) {
          if (typeof widget.setPresetValue === 'function') {
            widget.setPresetValue(val);
          } else {
            const parsed = parseFloat(val.replace(/^ver2:/, ''));
            if (Number.isFinite(parsed)) {
              widget.value = parsed;
            }
          }

          // Sync with parameter(s) if they exist
          if (widget instanceof BSBXYController) {
            const px = this._parameters.find((p) => p.getName() === `${widget.objectName}X`);
            const py = this._parameters.find((p) => p.getName() === `${widget.objectName}Y`);
            if (px) px.setFixedValue(widget.xValue);
            if (py) py.setFixedValue(widget.yValue);
          } else if (widget instanceof BSBHSliderBank || widget instanceof BSBVSliderBank) {
            for (const spec of this.buildParameterSpecs(widget)) {
              const param = this._parameters.find((p) => p.getName() === spec.name);
              if (param && !param.isAutomationEnabled()) param.setFixedValue(spec.fixedValue);
            }
          } else {
            const param = this._parameters.find((p) => p.getName() === widget.objectName);
            if (param) {
              param.setFixedValue(widget.value);
            }
          }
        }
        if (widget instanceof BSBGroup) {
          visit(widget.getChildren());
        }
      }
    };
    visit(this._graphicInterface.getRootGroup().getChildren());
    this.syncParametersFromWidgets();
    this._presetGroup.setCurrentPresetUniqueId(presetUniqueId);
    this._presetGroup.setCurrentPresetModified(false);
    return true;
  }

  /** Applies supported property changes to the widget identified by its persistent ID. */
  updateWidgetProperties(widgetId: string, properties: Record<string, unknown>): boolean {
    const widget = this._graphicInterface.findWidgetById(widgetId);
    if (!widget) return false;
    const previousObjectName = widget.objectName;
    const previousParameterSpecs = this.buildParameterSpecs(widget);
    const previousParameterNames = this.parameterNamesForWidget(widget);
    const previousName = previousObjectName.trim();
    const nextName =
      typeof properties.objectName === 'string' ? properties.objectName.trim() : previousName;
    if (previousName && nextName && nextName !== previousName) {
      const occupied = new Set([
        ...this.parameterNamesForWidget(this._graphicInterface.getRootGroup(), widget),
        ...this._parameters.map((parameter) => parameter.getName()),
      ]);
      let targets = previousParameterNames.map(
        (name) => nextName + name.slice(previousName.length),
      );
      if (
        (widget instanceof BSBHSliderBank || widget instanceof BSBVSliderBank) &&
        typeof properties.numberOfSliders === 'number' &&
        Number.isFinite(properties.numberOfSliders)
      ) {
        targets = Array.from(
          { length: Math.max(0, Math.floor(properties.numberOfSliders)) },
          (_, index) => `${nextName}_${index}`,
        );
      }
      for (const target of targets) {
        if (occupied.has(target)) {
          throw new Error(`BSB parameter name '${target}' is already in use; edit rejected`);
        }
      }
    }

    const applyFontPatch = (
      rootKey: 'font' | 'labelFont',
      field: 'name' | 'size' | 'style',
      value: unknown,
    ): boolean => {
      const target = widget as unknown as Record<string, unknown>;
      const current = target[rootKey];
      const next =
        current && typeof current === 'object'
          ? { ...(current as Record<string, unknown>) }
          : { name: 'Roboto', size: 12, style: 0 };

      if (field === 'name' && typeof value === 'string') {
        next.name = value;
      } else if (field === 'size' && typeof value === 'number') {
        next.size = value;
      } else if (field === 'style' && typeof value === 'number') {
        next.style = value;
      } else {
        return false;
      }

      target[rootKey] = next;
      return true;
    };

    for (const [key, value] of Object.entries(properties)) {
      switch (key) {
        case 'objectName':
          if (typeof value === 'string') widget.objectName = value;
          break;
        case 'x':
          if (typeof value === 'number') widget.x = value;
          break;
        case 'y':
          if (typeof value === 'number') widget.y = value;
          break;
        case 'value':
          if (typeof value === 'number') {
            widget.setValue(value);
          }
          break;
        case 'selected':
          if (typeof value === 'boolean') {
            widget.setValue(value ? 1 : 0);
          }
          break;
        case 'selectedIndex':
          if (typeof value === 'number') {
            widget.setValue(value);
          }
          break;
        case 'dropdownItems':
          if (widget instanceof BSBDropdown && Array.isArray(value)) {
            widget.dropdownItems = value.map((item) => {
              const record = item as Record<string, unknown>;
              return {
                name: typeof record.name === 'string' ? record.name : '',
                value: typeof record.value === 'string' ? record.value : '',
                uniqueId:
                  typeof record.uniqueId === 'string' && record.uniqueId.length > 0
                    ? record.uniqueId
                    : generatePrefixedUuid('dropdown'),
              };
            });
          }
          break;
        case 'fontSize':
          if (widget instanceof BSBDropdown && typeof value === 'number') {
            widget.setFontSize(value);
          }
          break;
        case 'lines':
          if (widget instanceof BSBLineObject) {
            widget.lines = normalizeBsbLinePatch(value);
          }
          break;
        case 'font.name':
          if (widget instanceof BSBGroup || widget instanceof BSBLabel) {
            applyFontPatch('font', 'name', value);
          }
          break;
        case 'font.size':
          if (widget instanceof BSBGroup || widget instanceof BSBLabel) {
            applyFontPatch('font', 'size', value);
          }
          break;
        case 'font.style':
          if (widget instanceof BSBGroup || widget instanceof BSBLabel) {
            applyFontPatch('font', 'style', value);
          }
          break;
        case 'labelFont.name':
          if (widget instanceof BSBKnob) {
            applyFontPatch('labelFont', 'name', value);
          }
          break;
        case 'labelFont.size':
          if (widget instanceof BSBKnob) {
            applyFontPatch('labelFont', 'size', value);
          }
          break;
        case 'labelFont.style':
          if (widget instanceof BSBKnob) {
            applyFontPatch('labelFont', 'style', value);
          }
          break;
        case 'defaultValue':
          if (typeof value === 'number') {
            widget.setValue(value);
          }
          break;
        case 'xValue':
          if (typeof value === 'number') {
            (widget as unknown as Record<string, unknown>)['xValue'] = value;
          }
          break;
        case 'yValue':
          if (typeof value === 'number') {
            (widget as unknown as Record<string, unknown>)['yValue'] = value;
          }
          break;
        case 'minimum':
          if (typeof value === 'number') {
            rescaleWidgetRangeMinimum(widget, value);
          }
          break;
        case 'maximum':
          if (typeof value === 'number') {
            rescaleWidgetRangeMaximum(widget, value);
          }
          break;
        case 'resolution':
          if (
            widget instanceof BSBHSlider ||
            widget instanceof BSBVSlider ||
            widget instanceof BSBHSliderBank ||
            widget instanceof BSBVSliderBank
          ) {
            if (typeof value === 'string') {
              widget.setResolutionText(value);
            } else if (typeof value === 'number') {
              widget.resolution = value;
            }
          }
          break;
        case 'resolutionDecimal':
          if (
            typeof value === 'string' &&
            (widget instanceof BSBHSlider ||
              widget instanceof BSBVSlider ||
              widget instanceof BSBHSliderBank ||
              widget instanceof BSBVSliderBank)
          ) {
            widget.setResolutionText(value);
          }
          break;
        default:
          if (key in widget) {
            (widget as unknown as Record<string, unknown>)[key] = value;
          }
          break;
      }
    }

    if (previousObjectName !== widget.objectName) {
      this.renameParametersForWidget(widget, previousObjectName, previousParameterNames);
    }

    this.removeUnmappedParameters(previousParameterNames);
    this.syncParametersFromWidgets();
    if (
      (widget instanceof BSBHSlider ||
        widget instanceof BSBVSlider ||
        widget instanceof BSBHSliderBank ||
        widget instanceof BSBVSliderBank) &&
      (typeof properties.resolution === 'string' ||
        typeof properties.resolution === 'number' ||
        typeof properties.resolutionDecimal === 'string')
    ) {
      this.pushWidgetResolutionToParameters(widget);
    }
    for (const [index, spec] of this.buildParameterSpecs(widget).entries()) {
      const parameter = this._parameters.find((candidate) => candidate.getName() === spec.name);
      if (!parameter) continue;
      const xy = widget instanceof BSBXYController;
      const xAxis = xy && spec.name === `${widget.objectName.trim()}X`;
      const minimumEdited =
        'minimum' in properties || (xy && (xAxis ? 'xMin' : 'yMin') in properties);
      const maximumEdited =
        'maximum' in properties || (xy && (xAxis ? 'xMax' : 'yMax') in properties);
      if (minimumEdited) {
        parameter.setMinimum(spec.minimum);
      }
      if (maximumEdited || 'dropdownItems' in properties) {
        parameter.setMaximum(spec.maximum);
      }
      const editedValue = xy
        ? typeof properties[xAxis ? 'xValue' : 'yValue'] === 'number'
        : typeof properties.value === 'number' ||
          typeof properties.selected === 'boolean' ||
          typeof properties.selectedIndex === 'number' ||
          typeof properties.defaultValue === 'number';
      const changedByResolution =
        ('resolution' in properties || 'resolutionDecimal' in properties) &&
        previousParameterSpecs[index]?.fixedValue !== spec.fixedValue;
      if (
        editedValue ||
        ((minimumEdited || maximumEdited || 'dropdownItems' in properties || changedByResolution) &&
          !parameter.isAutomationEnabled())
      ) {
        parameter.setFixedValue(spec.fixedValue);
      }
    }
    return true;
  }

  /** Updates one slider by widget ID and zero-based index, synchronizing its automation value when applicable. */
  updateSliderBankValue(widgetId: string, sliderIndex: number, value: number): boolean {
    const widget = this._graphicInterface.findWidgetById(widgetId);
    if (!(widget instanceof BSBHSliderBank) && !(widget instanceof BSBVSliderBank)) {
      return false;
    }

    if (sliderIndex < 0 || sliderIndex >= widget.sliders.length) {
      return false;
    }

    const clamped = clamp(value, widget.minimum, widget.maximum);
    widget.sliders[sliderIndex].setValue(clamped);

    if (widget.objectName) {
      const paramName = `${widget.objectName}_${sliderIndex}`;
      const param = this._parameters.find((candidate) => candidate.getName() === paramName);
      if (param) {
        param.setFixedValue(widget.sliders[sliderIndex].value);
      }
    }

    this.syncParametersFromWidgets();
    return true;
  }

  private parameterNamesForWidget(widget: BSBWidget, excluded?: BSBWidget): string[] {
    if (widget === excluded) return [];
    if (widget instanceof BSBGroup) {
      return widget.getChildren().flatMap((child) => this.parameterNamesForWidget(child, excluded));
    }
    return this.isParameterBackedWidget(widget)
      ? this.buildParameterSpecs(widget).map((spec) => spec.name)
      : [];
  }

  private removeUnmappedParameters(names: string[]): void {
    const remaining = new Set(this.parameterNamesForWidget(this._graphicInterface.getRootGroup()));
    const removed = new Set(names.filter((name) => !remaining.has(name)));
    if (removed.size > 0) {
      const kept = this._parameters.filter((parameter) => !removed.has(parameter.getName()));
      this._parameters = new ParameterList();
      this._parameters.push(...kept);
    }
  }

  /** Remove a widget and its unshared automation parameters. */
  removeWidget(widgetId: string): boolean {
    const widget = this._graphicInterface.findWidgetById(widgetId);
    if (!widget) return false;
    const names = this.parameterNamesForWidget(widget);
    if (!this._graphicInterface.removeWidget(widgetId)) return false;
    this.removeUnmappedParameters(names);
    return true;
  }

  /** Retained for callers that used to invalidate widget lookups. There is no cached state to clear. */
  invalidateGraphicInterfaceCache(): void {}

  /** Randomizes widgets and synchronizes changed fixed values for parameters with automation disabled. */
  randomizeGraphicInterface(): void {
    this.syncParametersFromWidgets();
    const widgets = new Map<BSBWidget, BSBParameterSpec[]>();
    const collect = (widget: BSBWidget): void => {
      if (widget instanceof BSBGroup) {
        for (const child of widget.getChildren()) collect(child);
      } else if (this.isParameterBackedWidget(widget)) {
        widgets.set(widget, this.buildParameterSpecs(widget));
      }
    };
    collect(this._graphicInterface.getRootGroup());
    this._graphicInterface.getRootGroup().randomize();
    const seen = new Set<string>();
    for (const [widget, before] of widgets) {
      for (const spec of this.buildParameterSpecs(widget)) {
        if (seen.has(spec.name)) continue;
        seen.add(spec.name);
        const previous = before.find((candidate) => candidate.name === spec.name);
        if (previous?.fixedValue === spec.fixedValue) continue;
        const parameter = this._parameters.find((candidate) => candidate.getName() === spec.name);
        if (parameter && !parameter.isAutomationEnabled()) parameter.setFixedValue(spec.fixedValue);
      }
    }
  }

  /** Updates the instrument and graphic interface together when toggling widget editing. */
  setBsbEditEnabled(enabled: boolean): void {
    this._graphicInterface.setEditEnabled(enabled);
    this._editEnabled = enabled;
  }

  /** Applies the supplied subset of editor grid settings. */
  setBsbGridSettings(settings: Partial<GridSettingsData>): void {
    this._graphicInterface.setGridSettings(settings);
  }

  /** Updates the named widget and its matching automation parameter. Returns false when no widget changes. */
  updateWidgetValue(objectName: string, value: number): boolean {
    const widget = this.findWidgetByObjectName(objectName);
    if (!widget || widget.value === value) {
      return false;
    }

    widget.setValue(value);

    // Sync with parameter if it exists
    const spec = this.buildParameterSpecs(widget).find((item) => item.name === objectName.trim());
    const param = this._parameters.find((p) => p.getName() === (spec?.name ?? objectName));
    if (param) {
      param.setFixedValue(spec?.fixedValue ?? widget.value);
    }

    this.syncParametersFromWidgets();
    return true;
  }

  private findWidgetByObjectName(objectName: string): BSBWidget | null {
    const visit = (widget: BSBWidget): BSBWidget | null => {
      if (widget.objectName === objectName) {
        return widget;
      }

      if (widget instanceof BSBGroup) {
        for (const child of widget.getChildren()) {
          const found = visit(child);
          if (found) return found;
        }
      }

      return null;
    };

    return visit(this._graphicInterface.getRootGroup());
  }

  /**
   * Recursively collect StringChannels from BSBGroup and its children.
   */
  private _collectStringChannels(group: any): StringChannel[] {
    const channels: StringChannel[] = [];
    if (!group) return channels;

    const getChildren = (group as any).getChildren;
    if (typeof getChildren !== 'function') return channels;

    for (const child of getChildren.call(group) || []) {
      if (child instanceof BSBFileSelector) {
        const sc = child.getStringChannel();
        if (sc) channels.push(sc);
      } else if (typeof (child as any).getChildren === 'function') {
        channels.push(...this._collectStringChannels(child));
      }
    }

    return channels;
  }

  // ─── XML Serialization ───

  saveAsXML(_objRefMap?: ObjRefSaveMap): Element {
    const elem = new Element('instrument');
    elem.setAttribute('type', 'blue.orchestra.BlueSynthBuilder');
    elem.setAttribute('enabled', this._enabled.toString());
    elem.setAttribute('editEnabled', this._editEnabled.toString());
    elem.addElement('name').setText(this._name);
    elem.addElement('comment').setText(this._comment);
    elem.addElement('globalOrc').setText(this._globalOrc || '');
    elem.addElement('globalSco').setText(this._globalSco || '');
    elem.addElement('instrumentText').setText(this._instrumentText || '');
    elem.addElement('alwaysOnInstrumentText').setText(this._alwaysOnInstrumentText || '');
    elem.addElement(this._graphicInterface.saveAsXML());

    const plist = new ParameterList();
    plist.push(...this.getParameters());
    elem.addElement(plist.saveAsXML());
    if (this._presetGroup) {
      elem.addElement(this._presetGroup.saveAsXML());
    }
    elem.addElement(this._opcodeList.saveAsXML());
    return elem;
  }

  /** Reconstructs the BlueSynthBuilder instrument from its Blue XML element, using the supplied diagnostic context when provided. */
  static loadFromXML(
    data: Element,
    _objRefMap?: ObjRefLoadMap,
    context?: XmlLoadContext,
    sink?: XmlDiagnosticSink,
  ): BlueSynthBuilder {
    const ctx = context ?? new XmlLoadContext(data);
    checkShape(
      data,
      ['type', 'enabled', 'editEnabled'],
      [
        'name',
        'comment',
        'globalOrc',
        'globalSco',
        'instrumentText',
        'alwaysOnInstrumentText',
        'graphicInterface',
        'parameterList',
        'bsbParameterList',
        'presetGroup',
        'opcodeList',
      ],
      ctx,
    );
    if (
      data.getName() !== 'instrument' ||
      data.getAttribute('type') !== 'blue.orchestra.BlueSynthBuilder'
    )
      throw ctx.at(data).error({
        code: 'type',
        member: '@type',
        message: 'Expected BlueSynthBuilder instrument.',
        recovery: 'Use the matching instrument type.',
      });
    for (const name of [
      'name',
      'comment',
      'globalOrc',
      'globalSco',
      'instrumentText',
      'alwaysOnInstrumentText',
    ]) {
      const child = data.getElement(name);
      if (child) readText(child, ctx);
    }
    if (data.getElement('parameterList') && data.getElement('bsbParameterList'))
      throw ctx.at(data.getElement('bsbParameterList')!).error({
        code: 'conflict',
        member: 'parameterList',
        value: 'bsbParameterList',
        message: 'Competing parameterList and bsbParameterList aliases.',
        recovery: 'Keep one parameter list.',
      });
    const bsb = new BlueSynthBuilder();

    bsb._enabled =
      data.getAttribute('enabled') === null
        ? true
        : parseXmlBoolean(data.getAttribute('enabled')!, ctx.at(data), '@enabled');

    const editEnabled = data.getAttribute('editEnabled');
    if (editEnabled !== null)
      bsb._editEnabled = parseXmlBoolean(editEnabled, ctx.at(data), '@editEnabled');

    const name = data.getTextString('name');
    bsb._name = name !== null ? name : '';

    const comment = data.getTextString('comment');
    if (comment) bsb._comment = comment;

    const instrText = data.getTextString('instrumentText');
    if (instrText) bsb._instrumentText = instrText;

    const alwaysOnText = data.getTextString('alwaysOnInstrumentText');
    if (alwaysOnText) bsb._alwaysOnInstrumentText = alwaysOnText;

    const globalOrc = data.getTextString('globalOrc');
    if (globalOrc) bsb._globalOrc = globalOrc;

    const globalSco = data.getTextString('globalSco');
    if (globalSco) bsb._globalSco = globalSco;

    // Load graphic interface
    const giElem = data.getElement('graphicInterface');
    if (giElem) {
      bsb._graphicInterface.loadFromXML(giElem, ctx);
    }

    // Load preset group
    const presetGroupElem = data.getElement('presetGroup');
    if (presetGroupElem) {
      bsb._presetGroup = PresetGroup.loadFromXML(presetGroupElem, ctx);
    }

    // Load parameters
    const paramListElem = data.getElement('parameterList') ?? data.getElement('bsbParameterList');
    if (paramListElem) {
      bsb._parameters = ParameterList.loadFromXML(paramListElem, ctx);
    }

    // Load opcode list (UDOs)
    const opcodeListElem = data.getElement('opcodeList');
    if (opcodeListElem) {
      bsb._opcodeList = OpcodeList.loadFromXML(opcodeListElem, ctx);
    }

    bsb.syncParametersFromWidgets();

    return context ? bsb : requireXmlValue(ctx.result(bsb), sink);
  }

  private renderTextWithReplacements(
    text: string,
    parameters?: Parameter[],
    consumeUdoReplacementValues = false,
  ): string {
    const unit = new BSBCompilationUnit();
    const replacementParameters = parameters ?? this.getParameters();
    this._graphicInterface.collectReplacements(unit, replacementParameters);

    let rendered = unit.replaceBSBValues(text);
    if (this._udoReplacementValues && this._udoReplacementValues.size > 0) {
      rendered = replaceOpcodeNames(this._udoReplacementValues, rendered);
      if (consumeUdoReplacementValues) {
        this._udoReplacementValues = null;
      }
    }

    return rendered;
  }

  override deepCopy(mode: CopyMode = 'duplication'): BlueSynthBuilder {
    return new BlueSynthBuilder(this, mode);
  }
}
