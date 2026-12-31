import { readLineXml } from '../../automation/line-xml';
import { isValidBsbColor } from './bsb-color';
import { XmlLoadContext } from '../../serialization/xml-load';
import { readBoolean } from '../../utilities/xml';
import { Element } from '../../serialization/xml-reader';
import { BSBWidget } from './bsb-widget';
import { BSBCompilationUnit } from './bsb-compilation-unit';
import { formatBlueNumber } from '../../utilities/number-format';
import { decodeBsbColorToCss, encodeCssColorToJavaInt } from './bsb-color';

export type SeparatorType = 'None' | 'Comma' | 'Single Quote';

export interface LinePoint {
  x: number;
  y: number;
}

export interface Line {
  varName: string;
  min: number;
  max: number;
  color: string;
  resolution?: string;
  rightBound?: boolean;
  endPointsLinked?: boolean;
  points: LinePoint[];
}

const LINE_PALETTE = [
  '#20dd00',
  '#0000ff',
  '#ffa500',
  '#008b00',
  '#ff00ff',
  '#cd3700',
  '#68228b',
  '#00688b',
  '#2f4f4f',
  '#cd1076',
  '#8b6914',
  '#458b74',
  '#8b4513',
  '#4169e1',
  '#8b7d6b',
  '#000080',
  '#7cfc00',
  '#483d8b',
  '#ffd700',
  '#838b8b',
  '#8b1a1a',
  '#7fff00',
  '#8b2323',
  '#8b7355',
  '#458b74',
  '#fa8072',
  '#8b3e2f',
  '#008b8b',
  '#458b00',
  '#a020f0',
];

export function normalizeBsbLineColor(color: string | number | undefined): string {
  return decodeBsbColorToCss(color, '#808080');
}

export function getBsbLinePaletteColor(index: number): string {
  return LINE_PALETTE[((index % LINE_PALETTE.length) + LINE_PALETTE.length) % LINE_PALETTE.length]!;
}

function createUniqueBsbLineNameFromNames(usedNames: Set<string>, fallbackIndex: number): string {
  for (let index = 0; index < fallbackIndex; index++) {
    const candidate = `line${index}`;
    if (!usedNames.has(candidate)) {
      return candidate;
    }
  }

  let nextIndex = fallbackIndex;
  while (usedNames.has(`line${nextIndex}`)) {
    nextIndex += 1;
  }
  return `line${nextIndex}`;
}

export function createUniqueBsbLineName(lines: Array<Pick<Line, 'varName'>>): string {
  const usedNames = new Set(lines.map((line) => line.varName).filter((name) => name.length > 0));
  return createUniqueBsbLineNameFromNames(usedNames, lines.length);
}

export function createDefaultBsbLine(existingLines: Array<Pick<Line, 'varName'>> = []): Line {
  return {
    varName: createUniqueBsbLineName(existingLines),
    min: 0,
    max: 1,
    color: getBsbLinePaletteColor(existingLines.length),
    resolution: '-1',
    rightBound: true,
    endPointsLinked: false,
    points: [
      { x: 0, y: 0.5 },
      { x: 1, y: 0.5 },
    ],
  };
}

export function normalizeBsbLinePatch(lines: unknown): Line[] {
  if (!Array.isArray(lines)) {
    return [];
  }

  const usedNames = new Set<string>();

  return lines.map((line, index) => {
    const record = line && typeof line === 'object' ? (line as Record<string, unknown>) : {};
    const rawName =
      typeof record.varName === 'string'
        ? record.varName
        : typeof record.name === 'string'
          ? record.name
          : '';
    let varName =
      rawName.trim().length > 0 ? rawName : createUniqueBsbLineNameFromNames(usedNames, index);
    if (usedNames.has(varName)) {
      varName = createUniqueBsbLineNameFromNames(usedNames, index);
    }
    usedNames.add(varName);

    const min = typeof record.min === 'number' && Number.isFinite(record.min) ? record.min : 0;
    const max = typeof record.max === 'number' && Number.isFinite(record.max) ? record.max : 1;
    const points =
      Array.isArray(record.points) && record.points.length > 0
        ? record.points.map((point) => {
            const pointRecord =
              point && typeof point === 'object' ? (point as Record<string, unknown>) : {};
            return {
              x:
                typeof pointRecord.x === 'number' && Number.isFinite(pointRecord.x)
                  ? pointRecord.x
                  : 0,
              y:
                typeof pointRecord.y === 'number' && Number.isFinite(pointRecord.y)
                  ? pointRecord.y
                  : 0,
            };
          })
        : [
            { x: 0, y: 0.5 },
            { x: 1, y: 0.5 },
          ];

    const endPointsLinked = record.endPointsLinked === true;
    if (endPointsLinked && points.length >= 2) {
      points[points.length - 1] = { ...points[points.length - 1]!, y: points[0]!.y };
    }

    return {
      varName,
      min,
      max,
      color: normalizeBsbLineColor(
        typeof record.color === 'string' || typeof record.color === 'number'
          ? record.color
          : getBsbLinePaletteColor(index),
      ),
      resolution: typeof record.resolution === 'string' ? record.resolution : '-1',
      rightBound: typeof record.rightBound === 'boolean' ? record.rightBound : true,
      endPointsLinked,
      points,
    };
  });
}

export function parseBsbLineFromXml(
  lineElem: Element,
  fallbackName: string,
  context = new XmlLoadContext(lineElem),
  xMax = 1,
  relativeXValues = true,
): Line {
  const color = lineElem.getAttribute('color');
  if (color !== null && !isValidBsbColor(color))
    throw context.at(lineElem).error({
      code: 'value',
      member: '@color',
      value: color,
      message: 'Invalid Line color.',
      recovery: 'Use a supported color encoding.',
    });
  const candidate = lineElem.clone();
  candidate.removeAttribute('color');
  context.anchor(candidate, lineElem);
  const line = readLineXml(candidate, context, [], 'bsb');
  let descending: number | undefined;
  let previousX = 0;
  for (const [index, point] of line.points.entries()) {
    const x = point.x * xMax;
    if (!Number.isFinite(x) || (relativeXValues && !Number.isFinite(x - previousX)))
      throw context.at(lineElem).error({
        code: 'value',
        message: 'Scaled Line coordinate or relative segment is not finite.',
        recovery: 'Use coordinates and an xMax that produce finite segment values.',
      });
    if (index > 0 && point.x < line.points[index - 1].x) descending ??= point.x;
    previousX = x;
  }
  if (descending !== undefined)
    context.at(lineElem).diagnostic({
      code: 'BSB-LINE-ORDER',
      severity: 'warning',
      member: 'linePoint',
      value: String(descending),
      message: 'The envelope moves backwards in x. Blue retained the Java point order.',
      recovery:
        'Review the descending segment before playback. Older Electron builds may reject this envelope.',
    });
  return {
    ...line,
    min: line.min!,
    max: line.max!,
    varName: line.varName || fallbackName,
    color: normalizeBsbLineColor(color ?? '#808080'),
  };
}

export function writeBsbLineToXml(linesElem: Element, line: Line): void {
  const lineElem = linesElem.addElement('line');
  lineElem.setAttribute('name', line.varName);
  lineElem.setAttribute('varName', line.varName);
  lineElem.setAttribute('version', '2');
  lineElem.setAttribute('max', String(line.max));
  lineElem.setAttribute('min', String(line.min));
  lineElem.setAttribute('bdresolution', line.resolution ?? '-1');
  lineElem.setAttribute('color', encodeCssColorToJavaInt(line.color));
  lineElem.setAttribute('rightBound', String(line.rightBound ?? false));
  lineElem.setAttribute('endPointsLinked', String(line.endPointsLinked ?? false));

  for (const point of line.points) {
    const pointElem = lineElem.addElement('linePoint');
    pointElem.setAttribute('x', String(point.x));
    pointElem.setAttribute('y', String(point.y));
  }
}

export class BSBLineObject extends BSBWidget {
  canvasWidth = 200;
  canvasHeight = 160;
  xMax = 1.0;
  relativeXValues = true;
  leadingZero = true;
  separatorType: SeparatorType = 'None';
  locked = false;
  lines: Line[] = [];

  override collectReplacements(unit: BSBCompilationUnit): void {
    for (const line of this.lines) {
      const key = `${this.objectName}_${line.varName}`;
      unit.addReplacementValue(key, this.getLineString(line));
    }
  }

  override getPresetValue(): string {
    const encodedLines = this.lines.map((line) => {
      const parts = [line.varName];
      for (const point of line.points) {
        parts.push(String(point.x), String(point.y));
      }
      return parts.join(':');
    });

    return ['version=2', ...encodedLines].join('@_@');
  }

  override setPresetValue(val: string): void {
    const parts = val.split('@_@');

    let version = 1;
    let startIndex = 0;
    if (parts[0]?.startsWith('version=')) {
      version = parseInt(parts[0].substring(8), 10) || 1;
      startIndex = 1;
    }

    for (let index = startIndex; index < parts.length; index++) {
      const lineStr = parts[index];
      const values = lineStr.split(':');
      const lineName = values[0];
      const line = this.lines.find((candidate) => candidate.varName === lineName);
      if (!line) continue;

      line.points = [];
      const range = line.max - line.min;

      for (let valueIndex = 1; valueIndex < values.length; valueIndex += 2) {
        const nextX = parseFloat(values[valueIndex]);
        const nextY = parseFloat(values[valueIndex + 1]);
        if (!Number.isFinite(nextX) || !Number.isFinite(nextY)) continue;

        line.points.push({
          x: nextX,
          y: version === 1 ? nextY * range + line.min : nextY,
        });
      }
    }
  }

  private getLineString(line: Line): string {
    if (line.points.length === 0) return '';

    const xVals = line.points.map((p) => p.x * this.xMax);
    const yVals = line.points.map((p) => p.y);

    if (this.relativeXValues) {
      for (let i = xVals.length - 1; i > 0; i--) {
        xVals[i] = xVals[i] - xVals[i - 1];
      }
    }

    const spacer = this.getSeparatorString();
    let buf = '';

    if (this.leadingZero) {
      buf += '0.0' + spacer;
    }

    buf += yVals[0];
    for (let i = 1; i < xVals.length; i++) {
      buf += spacer + formatBlueNumber(xVals[i]);
      buf += spacer + formatBlueNumber(yVals[i]);
    }

    return buf;
  }

  private getSeparatorString(): string {
    switch (this.separatorType) {
      case 'Comma':
        return ', ';
      case 'Single Quote':
        return "' ";
      default:
        return ' ';
    }
  }

  loadFromXML(data: Element, context = new XmlLoadContext(data)): void {
    this.loadFromXMLCommon(data, context);
    const cw = data.getTextString('canvasWidth');
    if (cw) this.canvasWidth = parseInt(cw, 10);
    const ch = data.getTextString('canvasHeight');
    if (ch) this.canvasHeight = parseInt(ch, 10);
    const xm = data.getTextString('xMax');
    if (xm) this.xMax = parseFloat(xm);
    const rxv = data.getElement('relativeXValues');
    if (rxv) this.relativeXValues = readBoolean(rxv, context);
    const lz = data.getElement('leadingZero');
    if (lz) this.leadingZero = readBoolean(lz, context);
    const lk = data.getElement('locked');
    if (lk) this.locked = readBoolean(lk, context);
    const st = data.getTextString('separatorType');
    if (st === 'NONE' || st === 'None') this.separatorType = 'None';
    if (st === 'COMMA' || st === 'Comma') this.separatorType = 'Comma';
    if (st === 'SINGLE_QUOTE' || st === 'Single Quote') this.separatorType = 'Single Quote';
    const cs = data.getElement('commaSeparated');
    if (cs && readBoolean(cs, context)) this.separatorType = 'Comma';
    this.lines = [];
    const linesElem = data.getElement('lines');
    if (linesElem) {
      const lineElems = linesElem.getElements('line');
      while (lineElems.hasMoreElements()) {
        const lineElem = lineElems.next();
        this.lines.push(
          parseBsbLineFromXml(lineElem, '', context, this.xMax, this.relativeXValues),
        );
      }
    }
  }
}
