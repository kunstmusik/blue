/**
 * Parameter — an automation parameter with points and curve type.
 * Mirrors the Java Parameter class: values and points stay binary64 doubles,
 * while the resolution is an exact Java-compatible decimal (the `bdresolution`
 * BigDecimal in Java Blue). Linear evaluation reproduces Java
 * `Line.getValue(double)` bit-for-bit, including early returns, duplicate-time
 * selection, the descending bias, and exact positive-resolution quantization.
 */
import { XmlLoadContext } from '../serialization/xml-load';
import { checkRoot, checkShape, parseXmlBoolean, parseXmlNumber } from '../utilities/xml';
import { readLineXml, readResolutionXml } from './line-xml';
import { Element } from '../serialization/xml-reader';
import { BlueDataObject } from '../blue-data-object';
import type { CopyMode } from '../deep-copyable';
import { clamp } from '../utilities/math-utils';
import { generatePrefixedUuid } from '../utilities/uuid';
import {
  JavaDecimal,
  javaDecimalIsQuantizationActive,
  normalizeLegacyResolution,
  parseJavaDecimal,
  quantizeToResolutionJava,
  snapToResolutionJava,
} from './java-decimal';

/** One authored point in a parameter's automation line. */
export interface AutomationPoint {
  /** Position of the point in the automation line's beat domain. */
  time: number;
  /** Authored parameter value at this point. */
  value: number;
}

/** Interpolation rule between adjacent automation points. */
export enum AutomationCurve {
  /** Holds the earlier value until the next point. */
  STEP = 'STEP',
  /** Interpolates linearly with Java Blue's evaluation and quantization rules. */
  LINEAR = 'LINEAR',
  /** Interpolates exponentially between values with a positive floor. */
  EXPONENTIAL = 'EXPONENTIAL',
}

function isPointsAscendingByTime(points: readonly AutomationPoint[]): boolean {
  for (let i = 1; i < points.length; i++) {
    if (!(points[i].time >= points[i - 1].time)) return false;
  }
  return true;
}

type ParameterSegmentResult =
  | { kind: 'exact'; value: number }
  | { kind: 'segment'; a: AutomationPoint; b: AutomationPoint };

function resolveParameterSegment(
  points: readonly AutomationPoint[],
  time: number,
  sorted: boolean,
): ParameterSegmentResult {
  const size = points.length;
  if (size === 0) {
    return { kind: 'exact', value: 0.0 };
  }
  const first = points[0];
  // Java compares `time == 0.0f` widened to double: -0.0 also matches
  if (size === 1 || time === 0.0) {
    return { kind: 'exact', value: first.value };
  }

  let aIndex = 0;
  let bIndex = -1;

  if (sorted && !Number.isNaN(time)) {
    let lo = 1;
    let hi = size - 1;
    let firstGe = size;
    while (lo <= hi) {
      const mid = (lo + hi) >>> 1;
      if (points[mid].time >= time) {
        firstGe = mid;
        hi = mid - 1;
      } else {
        lo = mid + 1;
      }
    }

    if (firstGe < size && points[firstGe].time === time) {
      if (firstGe === size - 1) {
        return { kind: 'exact', value: points[firstGe].value };
      }
      // last point of the same-time run wins
      let lastEq = firstGe;
      lo = firstGe + 1;
      hi = size - 1;
      while (lo <= hi) {
        const mid = (lo + hi) >>> 1;
        if (points[mid].time === time) {
          lastEq = mid;
          lo = mid + 1;
        } else {
          hi = mid - 1;
        }
      }
      return { kind: 'exact', value: points[lastEq].value };
    }

    if (firstGe < size) {
      bIndex = firstGe;
      aIndex = firstGe - 1;
    }
  } else {
    for (let i = 1; i < size; i++) {
      const candidate = points[i];
      if (candidate.time === time) {
        if (i === size - 1) {
          return { kind: 'exact', value: candidate.value };
        }
        // last point of the same-time run wins
        while (i < size) {
          const temp = points[i];
          if (temp.time !== time) {
            break;
          }
          bIndex = i;
          i++;
        }
        return { kind: 'exact', value: points[bIndex].value };
      }
      if (candidate.time < time) {
        aIndex = i;
      } else {
        bIndex = i;
        break;
      }
    }
  }

  if (bIndex === -1) {
    // time is at or beyond the last point (Java: b == a after the loop)
    return { kind: 'exact', value: points[size - 1].value };
  }
  if (bIndex === aIndex) {
    return { kind: 'exact', value: points[bIndex].value };
  }

  return { kind: 'segment', a: points[aIndex], b: points[bIndex] };
}

function quantizeEvaluatedValue(
  y: number,
  aValue: number,
  bValue: number,
  resolution: JavaDecimal,
): number {
  if (!javaDecimalIsQuantizationActive(resolution)) {
    return y;
  }
  let adjusted = y;
  if (bValue < aValue) {
    adjusted += resolution.doubleValue * 0.99;
  }
  const quantized = quantizeToResolutionJava(adjusted, resolution);
  return quantized !== null ? quantized : adjusted;
}

/** Raised when parameter XML carries a resolution that Java would reject. */
export class ParameterResolutionError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'ParameterResolutionError';
    this.code = code;
  }
}

/** The Java default resolution: exact decimal -1 (unquantized). */
export function defaultResolutionDecimal(): JavaDecimal {
  const parsed = parseJavaDecimal('-1');
  if (!parsed.ok) {
    throw new Error('default resolution failed to parse');
  }
  return parsed.value;
}

function rescale(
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

/** A Csound control value with optional timed automation, editable bounds, and Java-compatible decimal resolution. */
export class Parameter implements BlueDataObject {
  private _uniqueId = Parameter.generateUniqueId();
  private _name = '';
  private _label = '';
  private _minimum = 0;
  private _maximum = 1;
  private _curve: AutomationCurve = AutomationCurve.LINEAR;
  private _points: AutomationPoint[] = [];
  private _pointsSorted = true;
  private _enabled = false;
  private _resolution: JavaDecimal = defaultResolutionDecimal();
  private _compilationVarName: string | null = null;
  private _fixedValue = 0;
  private _lineColor = -8355712;
  private _evaluationTimeBounds: readonly [number, number] | undefined;

  private static generateUniqueId(): string {
    return generatePrefixedUuid('param');
  }

  private static formatDouble(v: number): string {
    const s = v.toString();
    if (s.includes('.') || s.includes('e') || s.includes('E')) return s;
    return s + '.0';
  }

  /** Returns the parameter name used to match its source widget or control. */
  getName(): string {
    return this._name;
  }
  /** Sets the source parameter name independently of its persistent ID. */
  setName(name: string): void {
    this._name = name;
  }

  /** Returns the persistent ID used by automation associations. */
  getUniqueId(): string {
    return this._uniqueId;
  }
  /** Replaces the persistent ID. Callers are responsible for updating references to the old ID. */
  setUniqueId(id: string): void {
    this._uniqueId = id;
  }

  /** Returns the label stored with the parameter. */
  getLabel(): string {
    return this._label;
  }
  /** Sets the stored display label without changing the name used for binding. */
  setLabel(label: string): void {
    this._label = label;
  }

  /** Returns the lower bound used when adjusting or snapping automation values. */
  getMinimum(): number {
    return this._minimum;
  }
  /** Changes the lower bound, rescaling existing values by default. Pass `truncate` to clamp instead, then apply the current resolution. */
  setMinimum(v: number, truncate = false): void {
    if (this._minimum === v) {
      return;
    }

    const oldMinimum = this._minimum;
    this._minimum = v;

    this._points = this._points.map((point) => ({
      ...point,
      value: truncate
        ? snapToResolutionJava(
            clamp(point.value, this._minimum, this._maximum),
            this._minimum,
            this._maximum,
            this._resolution,
          )
        : rescale(
            point.value,
            oldMinimum,
            this._maximum,
            this._minimum,
            this._maximum,
            this._resolution,
          ),
    }));

    this._fixedValue = truncate
      ? snapToResolutionJava(
          clamp(this._fixedValue, this._minimum, this._maximum),
          this._minimum,
          this._maximum,
          this._resolution,
        )
      : rescale(
          this._fixedValue,
          oldMinimum,
          this._maximum,
          this._minimum,
          this._maximum,
          this._resolution,
        );
  }

  /** Returns the upper bound used when adjusting or snapping automation values. */
  getMaximum(): number {
    return this._maximum;
  }
  /** Changes the upper bound, rescaling existing values by default. Pass `truncate` to clamp instead, then apply the current resolution. */
  setMaximum(v: number, truncate = false): void {
    if (this._maximum === v) {
      return;
    }

    const oldMaximum = this._maximum;
    this._maximum = v;

    this._points = this._points.map((point) => ({
      ...point,
      value: truncate
        ? snapToResolutionJava(
            clamp(point.value, this._minimum, this._maximum),
            this._minimum,
            this._maximum,
            this._resolution,
          )
        : rescale(
            point.value,
            this._minimum,
            oldMaximum,
            this._minimum,
            this._maximum,
            this._resolution,
          ),
    }));

    this._fixedValue = truncate
      ? snapToResolutionJava(
          clamp(this._fixedValue, this._minimum, this._maximum),
          this._minimum,
          this._maximum,
          this._resolution,
        )
      : rescale(
          this._fixedValue,
          this._minimum,
          oldMaximum,
          this._minimum,
          this._maximum,
          this._resolution,
        );
  }

  /** Returns the interpolation rule used between points. */
  getCurve(): AutomationCurve {
    return this._curve;
  }
  /** Changes how the stored points are interpolated without rewriting them. */
  setCurve(c: AutomationCurve): void {
    this._curve = c;
  }

  /** Returns the number of authored points, including points at the same time. */
  getPointCount(): number {
    return this._points.length;
  }

  /** Returns detached copies of the stored automation points in their current order. */
  getPoints(): AutomationPoint[] {
    return this._points.map((point) => ({ time: point.time, value: point.value }));
  }
  /** Replaces the line with copies of the supplied points in their supplied order. */
  setPoints(points: AutomationPoint[]): void {
    this._points = points.map((point) => ({ time: point.time, value: point.value }));
    this._pointsSorted = isPointsAscendingByTime(this._points);
  }

  /** Adds an automation point, retaining insertion order among points at the same time. */
  addPoint(time: number, value: number): void {
    const point: AutomationPoint = { time, value };
    if (!this._pointsSorted || Number.isNaN(time)) {
      this._points.push(point);
      if (!Number.isNaN(time)) {
        this._points.sort((a, b) => a.time - b.time);
        this._pointsSorted = isPointsAscendingByTime(this._points);
      } else {
        this._pointsSorted = false;
      }
      return;
    }
    // Keep stable relative order for equal timestamps while avoiding O(N log N) sort.
    let lo = 0;
    let hi = this._points.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (this._points[mid].time <= time) {
        lo = mid + 1;
      } else {
        hi = mid;
      }
    }
    if (lo === this._points.length) {
      this._points.push(point);
    } else {
      this._points.splice(lo, 0, point);
    }
  }

  /** Reports whether evaluation uses automation instead of the fixed value. */
  isEnabled(): boolean {
    return this._enabled;
  }
  /** Sets whether evaluation uses the automation line or the fixed value. */
  setEnabled(e: boolean): void {
    this._enabled = e;
  }

  /**
   * Set automation enabled state.
   */
  setAutomationEnabled(e: boolean): void {
    this._enabled = e;
  }

  /**
   * The exact resolution as a Java-compatible decimal. This is the sole
   * quantization selector; `0.1` and `0.10` are distinct resolutions.
   */
  getResolutionDecimal(): JavaDecimal {
    return this._resolution;
  }

  /**
   * Sets the exact resolution. Mirrors Java Parameter.setResolution: the
   * nested line receives the resolution and every point snaps to the grid
   * (clamped to the parameter bounds) exactly as LineUtils.snapToResolution
   * does in Java Blue.
   */
  setResolutionDecimal(resolution: JavaDecimal): void {
    this._resolution = resolution;
    this._points = this._points.map((point) => ({
      ...point,
      value: snapToResolutionJava(point.value, this._minimum, this._maximum, resolution),
    }));
  }

  /**
   * Derived numeric projection of the exact resolution (Java
   * `BigDecimal.doubleValue()`). Display/preview only; it is never the
   * authority for evaluation or persistence.
   */
  getResolution(): number {
    return this._resolution.doubleValue;
  }

  /**
   * Legacy numeric setter retained for callers that only have a double:
   * applies Java's legacy normalization (exact construction, scale-5
   * HALF_UP, strip trailing zeros) so no double-only conversion becomes the
   * source of truth.
   */
  setResolution(r: number): void {
    const normalized = normalizeLegacyResolution(r);
    if (normalized.ok) {
      this.setResolutionDecimal(normalized.value);
    }
  }

  /** Canonical Java BigDecimal.toString() text of the exact resolution. */
  getResolutionText(): string {
    return this._resolution.canonicalText;
  }

  /**
   * Parses canonical decimal text as the exact resolution. Throws
   * ParameterResolutionError when the text is not accepted by the Java
   * BigDecimal(String) grammar.
   */
  setResolutionText(text: string): void {
    const parsed = parseJavaDecimal(text);
    if (!parsed.ok) {
      throw new ParameterResolutionError(parsed.code, parsed.message);
    }
    this.setResolutionDecimal(parsed.value);
  }

  /** Returns the generated Csound variable name, or `null` before assignment. */
  getCompilationVarName(): string | null {
    return this._compilationVarName;
  }
  /** Stores the generated Csound variable name for the current compilation. */
  setCompilationVarName(name: string): void {
    this._compilationVarName = name;
  }

  /**
   * Fixed value for non-automated parameters.
   */
  getFixedValue(): number {
    return this._fixedValue;
  }
  /** Sets the value used when automation is disabled. */
  setFixedValue(v: number): void {
    this._fixedValue = v;
  }

  /** Returns the stored packed color used for drawing the automation line. */
  getLineColor(): number {
    return this._lineColor;
  }
  /** Sets the packed display color for the automation line. */
  setLineColor(c: number): void {
    this._lineColor = c;
  }

  /**
   * Reports the automation flag independently of how many points the line contains.
   */
  isAutomationEnabled(): boolean {
    return this._enabled;
  }

  /**
   * Value at a specific time. Automated parameters evaluate the Java
   * `Line.getValue(double)` sequence (bit-exact for the LINEAR curve);
   * non-automated parameters return the fixed value, matching Java
   * Parameter.getValue(time).
   */
  getValue(time: number): number {
    if (!this.isAutomationEnabled()) {
      return this._fixedValue;
    }
    if (this._evaluationTimeBounds) {
      time = clamp(time, this._evaluationTimeBounds[0], this._evaluationTimeBounds[1]);
    }
    if (this._curve === AutomationCurve.LINEAR) {
      return this.evaluateJavaLinear(time);
    }
    return this.evaluateExtensionCurve(time);
  }

  /** Render-only domain for a compiled Sound occurrence; never serialized. */
  setEvaluationTimeBounds(start: number, end: number): void {
    this._evaluationTimeBounds = [start, end];
  }

  /**
   * Java blue.components.lines.Line.getValue(double), reproduced exactly:
   * early returns for the empty line, single points, and time zero; direct
   * point hits with last-of-run duplicate selection; last-point behavior
   * beyond the line; the Java double operation order for interpolation; the
   * descending bias; and exact positive-resolution quantization.
   */
  private evaluateJavaLinear(time: number): number {
    const segment = resolveParameterSegment(this._points, time, this._pointsSorted);
    if (segment.kind === 'exact') {
      return segment.value;
    }

    const { a, b } = segment;
    const m = (b.value - a.value) / (b.time - a.time);
    const x = time - a.time;
    const y = m * x + a.value;
    return quantizeEvaluatedValue(y, a.value, b.value, this._resolution);
  }

  /**
   * STEP and EXPONENTIAL curves are Blue extensions without a Java Line
   * equivalent: only their quantization stage claims Java parity. The
   * calculation keeps its pre-feature formula on the Java-selected segment
   * and then applies the exact quantizer when the resolution is active.
   */
  private evaluateExtensionCurve(time: number): number {
    const segment = resolveParameterSegment(this._points, time, this._pointsSorted);
    if (segment.kind === 'exact') {
      return segment.value;
    }

    const { a, b } = segment;
    let y: number;
    if (this._curve === AutomationCurve.STEP) {
      y = time < b.time ? a.value : b.value;
    } else {
      const t = (time - a.time) / (b.time - a.time);
      const v1 = Math.max(a.value, 0.0001);
      const v2 = Math.max(b.value, 0.0001);
      y = v1 * Math.pow(v2 / v1, t);
    }
    return quantizeEvaluatedValue(y, a.value, b.value, this._resolution);
  }

  /** Writes the authored settings and points, including exact decimal resolution, to a new XML element. */
  saveAsXML(): Element {
    const elem = new Element('parameter');
    elem.setAttribute('uniqueId', this._uniqueId);
    elem.setAttribute('name', this._name);
    elem.setAttribute('label', this._label);
    elem.setAttribute('min', Parameter.formatDouble(this._minimum));
    elem.setAttribute('max', Parameter.formatDouble(this._maximum));
    elem.setAttribute('bdresolution', this._resolution.canonicalText);
    elem.setAttribute('curve', this._curve);
    elem.setAttribute('automationEnabled', this._enabled.toString());
    elem.setAttribute('value', Parameter.formatDouble(this._fixedValue));

    const lineElem = elem.addElement('line');
    lineElem.setAttribute('name', '');
    lineElem.setAttribute('version', '2');
    lineElem.setAttribute('max', Parameter.formatDouble(this._maximum));
    lineElem.setAttribute('min', Parameter.formatDouble(this._minimum));
    lineElem.setAttribute('bdresolution', this._resolution.canonicalText);
    lineElem.setAttribute('color', this._lineColor.toString());
    lineElem.setAttribute('rightBound', 'false');
    lineElem.setAttribute('endPointsLinked', 'false');

    for (const pt of this._points) {
      const ptElem = lineElem.addElement('linePoint');
      ptElem.setAttribute('x', Parameter.formatDouble(pt.time));
      ptElem.setAttribute('y', Parameter.formatDouble(pt.value));
    }

    return elem;
  }

  /** Validates and loads an automation parameter, including its line and exact resolution. */
  static loadFromXML(data: Element, context = new XmlLoadContext(data)): Parameter {
    checkShape(
      data,
      [
        'uniqueId',
        'name',
        'label',
        'min',
        'max',
        'resolution',
        'bdresolution',
        'curve',
        'automationEnabled',
        'enabled',
        'value',
      ],
      ['line', 'points'],
      context,
    );
    checkRoot(data, 'parameter', context);
    const at = context.at(data);
    const fail = (member: string, message: string): never => {
      throw at.error({
        code: 'value',
        member,
        message,
        recovery: 'Supply valid, unambiguous automation data.',
      });
    };
    const param = new Parameter();
    const uid = data.getAttribute('uniqueId');
    if (uid !== null) {
      if (!uid.trim()) fail('@uniqueId', 'Parameter identity must not be empty.');
      param._uniqueId = uid;
    }
    param._name = data.getAttribute('name') ?? '';
    param._label = data.getAttribute('label') ?? '';
    param._minimum = parseXmlNumber(data.getAttribute('min') ?? '0', at, '@min');
    param._maximum = parseXmlNumber(data.getAttribute('max') ?? '1', at, '@max');
    if (param._minimum > param._maximum) fail('@min', 'Parameter minimum exceeds maximum.');
    const resolution = parseJavaDecimal(readResolutionXml(data, context));
    if (!resolution.ok) fail('@bdresolution', resolution.message);
    else param._resolution = resolution.value;
    const currentEnabled = data.getAttribute('automationEnabled');
    const oldEnabled = data.getAttribute('enabled');
    const enabled =
      currentEnabled === null ? null : parseXmlBoolean(currentEnabled, at, '@automationEnabled');
    const old = oldEnabled === null ? null : parseXmlBoolean(oldEnabled, at, '@enabled');
    if (enabled !== null && old !== null && enabled !== old)
      fail('@enabled', 'Conflicting automation-enabled aliases.');
    param._enabled = enabled ?? old ?? false;
    const curve = data.getAttribute('curve');
    if (curve !== null) {
      if (!Object.values(AutomationCurve).includes(curve as AutomationCurve))
        fail('@curve', 'Unsupported automation curve.');
      param._curve = curve as AutomationCurve;
    }
    const fixedValue = data.getAttribute('value');
    if (fixedValue !== null) param._fixedValue = parseXmlNumber(fixedValue, at, '@value');
    const lineNode = data.getElement('line');
    const pointsNode = data.getElement('points');
    if (lineNode && pointsNode) fail('points', 'Current and historical point containers coexist.');
    if (lineNode) {
      const line = readLineXml(lineNode, context, ['curveType']);
      const oldCurve = lineNode.getAttribute('curveType');
      if (oldCurve !== null) {
        const mapped = {
          CONSTANT: AutomationCurve.STEP,
          LINEAR: AutomationCurve.LINEAR,
          EXPONENTIAL: AutomationCurve.EXPONENTIAL,
        }[oldCurve];
        if (!mapped) fail('curveType', 'Unsupported historical automation curve.');
        else {
          if (curve !== null && mapped !== param._curve)
            fail('curveType', 'Conflicting curve aliases.');
          param._curve = mapped;
        }
      }
      param._lineColor = line.color;
      param._points = line.points.map((point) => ({
        time: point.x,
        value: snapToResolutionJava(point.y, line.min!, line.max!, param._resolution),
      }));
    }
    if (pointsNode) {
      checkShape(pointsNode, [], ['point'], context, ['point']);
      param._points = pointsNode
        .getElements('point')
        .toArray()
        .map((point) => {
          checkShape(point, ['time', 'value'], [], context);
          const time = point.getAttribute('time');
          const value = point.getAttribute('value');
          if (time === null || value === null)
            throw context.at(point).error({
              code: 'cardinality',
              message: 'Point requires time and value.',
              recovery: 'Supply both finite coordinates.',
            });
          return {
            time: parseXmlNumber(time, context.at(point), '@time'),
            value: parseXmlNumber(value, context.at(point), '@value'),
          };
        });
    }
    for (let i = 0; i < param._points.length; i++) {
      if (i > 0 && param._points[i].time < param._points[i - 1].time)
        fail('points', 'Automation points must retain ascending time order.');
      if (!Number.isFinite(param._points[i].value))
        fail('points', 'Resolution synchronization produced a nonfinite point.');
    }
    if (fixedValue === null && param._points.length) param._fixedValue = param._points[0].value;
    return param;
  }

  /** Copies the automation data. Only history retains the parameter ID and live Csound binding. */
  deepCopy(mode: CopyMode = 'duplication'): BlueDataObject {
    const copy = new Parameter();
    if (mode === 'history') {
      copy._uniqueId = this._uniqueId;
      copy._compilationVarName = this._compilationVarName;
    }
    copy._name = this._name;
    copy._label = this._label;
    copy._minimum = this._minimum;
    copy._maximum = this._maximum;
    copy._curve = this._curve;
    copy._points = this._points.map((point) => ({ ...point }));
    copy._pointsSorted = this._pointsSorted;
    copy._enabled = this._enabled;
    copy._resolution = this._resolution;
    copy._fixedValue = this._fixedValue;
    copy._lineColor = this._lineColor;
    copy._evaluationTimeBounds = this._evaluationTimeBounds;
    return copy;
  }
}
