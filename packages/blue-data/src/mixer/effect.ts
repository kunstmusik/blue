/**
 * Effect — a mixer effect with BSB-like code compilation.
 * Mirrors the Java Effect class.
 *
 * Effects have code with `<objectName>` placeholders (like BSB instruments),
 * a graphic interface with widgets, and a parameterList.
 * During CSD generation, effects produce UDOs (blueEffectN).
 */
import { Element } from '../serialization/xml-reader';
import { XmlLoadContext, requireXmlValue, type XmlDiagnosticSink } from '../serialization/xml-load';
import { checkRoot, checkShape, readText, readBoolean, readInt, readEnum } from '../utilities/xml';

import { BlueDataObject } from '../blue-data-object';
import { CopyMode } from '../deep-copyable';
import { Parameter } from '../automation/parameter';
import { BSBGraphicInterface } from '../instruments/blue-synth-builder/bsb-graphic-interface';
import { BSBCompilationUnit } from '../instruments/blue-synth-builder/bsb-compilation-unit';
import { OpcodeDefinition } from '../opcodes/opcode-definition';
import { OpcodeList } from '../opcodes/opcode-list';
import { UDOStyle } from '../opcodes/udo-style';
import { appendUserDefinedOpcodes } from '../opcodes/udo-utilities';
import { replaceOpcodeNames } from '../utilities/text';

let nextEffectRuntimeIdentity = 1;

const PRIVATE_EFFECT_TOKENS = new RegExp(
  [
    /"(?:\\.|[^"\\])*"|\{\{[\s\S]*?\}\}|\/\*[\s\S]*?\*\/|\/\/[^\n]*|;[^\n]*/.source,
    /#[ \t]*define[ \t]+[A-Za-z_][A-Za-z0-9_]*(?:\([^#)]*\))?/.source,
    /#[ \t]*(?:undef|ifn?def)[ \t]+[A-Za-z_][A-Za-z0-9_]*/.source,
    /\$`?[A-Za-z_][A-Za-z0-9_`]*/.source,
    /[A-Za-z_][A-Za-z0-9_]*/.source,
  ].join('|'),
  'g',
);

export class Effect implements BlueDataObject {
  private _runtimeIdentity = `effect-${nextEffectRuntimeIdentity++}`;
  private _name = 'New Effect';
  private _enabled = true;
  private _numIns = 2;
  private _numOuts = 2;
  private _code = '';
  private _style: UDOStyle = UDOStyle.MODERN;
  private _graphicInterface = new BSBGraphicInterface();
  private _parameters: Parameter[] = [];
  private _opcodeList = new OpcodeList();
  private _comments = '';

  /** Returns the session-local owner ID used by an interactive mixer. It is never saved to XML. */
  getRuntimeIdentity(): string {
    return this._runtimeIdentity;
  }

  /** Sets the editor's session-local owner ID. Moves and history preserve this ID. */
  setRuntimeIdentity(identity: string): void {
    this._runtimeIdentity = identity;
  }

  /** Returns the name stored on the effect. */
  getName(): string {
    return this._name;
  }
  /** Sets the name stored on the effect. */
  setName(name: string): void {
    this._name = name;
  }

  /** Reports whether the effect is enabled. */
  isEnabled(): boolean {
    return this._enabled;
  }
  /** Sets the enabled stored on the effect. */
  setEnabled(enabled: boolean): void {
    this._enabled = enabled;
  }

  /** Returns the num ins stored on the effect. */
  getNumIns(): number {
    return this._numIns;
  }
  /** Sets the num ins stored on the effect. */
  setNumIns(n: number): void {
    this._numIns = n;
  }

  /** Returns the num outs stored on the effect. */
  getNumOuts(): number {
    return this._numOuts;
  }
  /** Sets the num outs stored on the effect. */
  setNumOuts(n: number): void {
    this._numOuts = n;
  }

  /** Returns the Csound code authored for the effect. */
  getCode(): string {
    return this._code;
  }
  /** Replaces the Csound code used by the effect. */
  setCode(code: string): void {
    this._code = code;
  }

  /** Returns the comments stored on the effect. */
  getComments(): string {
    return this._comments;
  }
  /** Sets the comments stored on the effect. */
  setComments(comments: string): void {
    this._comments = comments;
  }

  /** Returns the style stored on the effect. */
  getStyle(): UDOStyle {
    return this._style;
  }
  /** Sets the style stored on the effect. */
  setStyle(style: UDOStyle): void {
    this._style = style;
  }

  /** Returns the editable BlueSynthBuilder graphics model. */
  getGraphicInterface(): BSBGraphicInterface {
    return this._graphicInterface;
  }

  /** Returns the editable automation parameters owned by the effect. */
  getParameters(): Parameter[] {
    return [...this._parameters];
  }

  /** Replaces the effect's collection of automation parameters. */
  setParameters(parameters: Parameter[]): void {
    this._parameters = [...parameters];
  }

  /** Adds an automation parameter to the effect. */
  addParameter(parameter: Parameter): void {
    this._parameters.push(parameter);
  }

  /** Returns the collection of user-defined Csound opcodes. */
  getOpcodeList(): OpcodeList {
    return this._opcodeList;
  }

  /**
   * Generate a UDO from this effect's code.
   * Returns the UDO as a CSD string, using classic or modern style.
   * @param privateName - Optional generated opcode name. Dependencies are also private to this name.
   */
  generateUDO(
    effectId: number,
    parameters?: Parameter[],
    udoList?: OpcodeList,
    privateName?: string,
  ): string {
    if (!this._code) return '';

    const compiledCode = this.compileProcessingCode(parameters, udoList, privateName);
    const udo = new OpcodeDefinition();
    udo.setName(privateName ?? `blueEffect${effectId}`);
    if (!privateName) udo.setCommentText(this._name);
    udo.setStyle(this._style);

    const inArgs = [];
    for (let i = 0; i < this._numIns; i++) inArgs.push(`ain${i + 1}`);
    const outArgs = [];
    for (let i = 0; i < this._numOuts; i++) outArgs.push(`aout${i + 1}`);

    if (this._style === UDOStyle.CLASSIC) {
      const inTypes = this._getSigTypes(this._numIns);
      const outTypes = this._getSigTypes(this._numOuts);
      udo.setInTypes(inTypes);
      udo.setOutTypes(outTypes);
      udo.setInputArguments('');
      udo.setCode(`${inArgs.join(',')}\txin\n\n${compiledCode}\n\nxout\t${outArgs.join(',')}\n\n`);
    } else {
      const outTypes = this._getCommaSeparatedSigTypes(this._numOuts);
      udo.setInputArguments(inArgs.join(', '));
      udo.setOutTypes(outTypes);
      udo.setInTypes('');
      udo.setCode([compiledCode, '', '', `xout\t${outArgs.join(',')}`, ''].join('\n'));
    }

    return udo.generateCode();
  }

  /** Compiles the authored processing statements and appends their dependencies without wrapping audio I/O. */
  compileProcessingCode(
    parameters?: Parameter[],
    udoList?: OpcodeList,
    privateName?: string,
  ): string {
    const replacementParameters = parameters ?? this._parameters;
    const udoReplacementValues =
      udoList && !privateName ? appendUserDefinedOpcodes(this._opcodeList, udoList) : null;

    // Compile BSB widget replacements
    const unit = new BSBCompilationUnit();
    this._graphicInterface.collectReplacements(unit, replacementParameters);
    let compiledCode = unit.replaceBSBValues(this._code);

    // If GI didn't load (async), fall back to parameter-based replacement
    if (compiledCode.includes('<')) {
      compiledCode = this.compileWithParameters(compiledCode, replacementParameters);
    }

    if (udoReplacementValues && udoReplacementValues.size > 0) {
      compiledCode = replaceOpcodeNames(udoReplacementValues, compiledCode);
    }

    if (privateName && udoList) {
      const dependencies = new OpcodeList(this._opcodeList).getOpcodes();
      const names = new Map(
        dependencies.map((dependency, index) => [
          dependency.getName(),
          `${privateName}_dependency_${index}`,
        ]),
      );
      for (const dependency of dependencies) {
        dependency.setName(names.get(dependency.getName())!);
        dependency.setCode(replacePrivateEffectOpcodeNames(dependency.getCode(), names));
        udoList.addOpcode(dependency);
      }
      compiledCode = replacePrivateEffectOpcodeNames(compiledCode, names);
    }

    return compiledCode;
  }

  private _getSigTypes(num: number): string {
    return 'a'.repeat(num);
  }

  private _getCommaSeparatedSigTypes(num: number): string {
    if (num === 0) return '';
    const parts: string[] = [];
    for (let i = 0; i < num; i++) parts.push('a');
    return parts.join(', ');
  }

  /**
   * Compile effect code using its own parameter list as fallback.
   * Replaces `<paramName>` tokens with parameter values or compilation variable names.
   */
  private compileWithParameters(code: string, externalParams?: Parameter[]): string {
    let result = code;

    // First try external parameters (for compilation variable names)
    if (externalParams) {
      for (const param of externalParams) {
        const name = param.getName();
        const varName = param.getCompilationVarName();
        if (name && varName) {
          result = result.replaceAll(`<${name}>`, varName);
        }
      }
    }

    // Fall back to this effect's own parameters for remaining tokens
    for (const param of this._parameters) {
      const name = param.getName();
      const varName = param.getCompilationVarName();
      if (name && varName) {
        result = result.replaceAll(`<${name}>`, varName);
      } else if (name) {
        result = result.replaceAll(`<${name}>`, param.getFixedValue().toString());
      }
    }

    return result;
  }

  saveAsXML(): Element {
    const elem = new Element('effect');
    elem.addElement('style').setText(this._style);
    elem.addElement('name').setText(this._name);
    elem.addElement('enabled').setText(this._enabled.toString());
    elem.addElement('numIns').setText(this._numIns.toString());
    elem.addElement('numOuts').setText(this._numOuts.toString());
    if (this._code) elem.addElement('code').setText(this._code);
    elem.addElement('comments').setText(this._comments);
    elem.addElement(this._opcodeList.saveAsXML());
    elem.addElement(this._graphicInterface.saveAsXML());

    const parameterList = new Element('parameterList');
    for (const parameter of this._parameters) {
      parameterList.addElement(parameter.saveAsXML());
    }
    elem.addElement(parameterList);

    return elem;
  }

  /** Reconstructs the effect from its Blue XML element, using the supplied diagnostic context when provided. */
  static loadFromXML(data: Element, context?: XmlLoadContext, sink?: XmlDiagnosticSink): Effect {
    const ctx = context ?? new XmlLoadContext(data);
    checkRoot(data, 'effect', ctx);
    checkShape(
      data,
      [],
      [
        'style',
        'name',
        'enabled',
        'numIns',
        'numOuts',
        'code',
        'comments',
        'opcodeList',
        'graphicInterface',
        'parameterList',
        'bsbParameterList',
      ],
      ctx,
    );
    const effect = new Effect();
    effect._style = UDOStyle.CLASSIC;
    for (const child of data.getElements()) {
      switch (child.getName()) {
        case 'style':
          effect._style = readEnum(child, [UDOStyle.CLASSIC, UDOStyle.MODERN], ctx);
          break;
        case 'name':
          effect._name = readText(child, ctx);
          break;
        case 'enabled':
          effect._enabled = readBoolean(child, ctx);
          break;
        case 'numIns':
          effect._numIns = readInt(child, ctx, 0, 2147483647);
          break;
        case 'numOuts':
          effect._numOuts = readInt(child, ctx, 0, 2147483647);
          break;
        case 'code':
          effect._code = readText(child, ctx);
          break;
        case 'comments':
          effect._comments = readText(child, ctx);
          break;
        case 'opcodeList':
          effect._opcodeList = OpcodeList.loadFromXML(child, ctx);
          break;
        case 'graphicInterface':
          effect._graphicInterface.loadFromXML(child, ctx);
          break;
        case 'parameterList':
        case 'bsbParameterList': {
          if (data.getElement('parameterList') && data.getElement('bsbParameterList'))
            throw ctx.at(child).error({
              code: 'conflict',
              message: 'Competing parameter list representations.',
              recovery: 'Keep one supported parameter list.',
            });
          checkShape(child, [], ['parameter'], ctx, ['parameter']);
          effect._parameters = child
            .getElements('parameter')
            .toArray()
            .map((parameter) => Parameter.loadFromXML(parameter, ctx));
          break;
        }
      }
    }
    return context ? effect : requireXmlValue(ctx.result(effect), sink);
  }

  deepCopy(mode: CopyMode = 'duplication'): BlueDataObject {
    const copy = new Effect();
    if (mode === 'history') copy._runtimeIdentity = this._runtimeIdentity;
    copy._name = this._name;
    copy._enabled = this._enabled;
    copy._numIns = this._numIns;
    copy._numOuts = this._numOuts;
    copy._code = this._code;
    copy._style = this._style;
    copy._comments = this._comments;
    copy._graphicInterface = this._graphicInterface.deepCopy(mode);
    copy._parameters = this._parameters.map((param) => param.deepCopy(mode) as Parameter);
    copy._opcodeList = OpcodeList.loadFromXML(this._opcodeList.saveAsXML());
    return copy;
  }
}

function replacePrivateEffectOpcodeNames(code: string, names: ReadonlyMap<string, string>): string {
  if (names.size === 0) return code;
  // Macro names and formal arguments have their own namespace. Literal UDO
  // calls in macro bodies still need to follow the private declaration.
  return code.replace(PRIVATE_EFFECT_TOKENS, (token) => names.get(token) ?? token);
}
