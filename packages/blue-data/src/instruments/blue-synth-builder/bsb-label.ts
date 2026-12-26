import { XmlLoadContext } from '../../serialization/xml-load';
/**
 * BSBLabel — static text label.
 * Does not contribute replacement values — visual only.
 */
import { Element } from '../../serialization/xml-reader';
import { BSBWidget } from './bsb-widget';
import { BSBCompilationUnit } from './bsb-compilation-unit';
import { loadFontFromXML, type BSBFont } from './bsb-knob';
import {
  hasLegacySwingHtmlSize,
  parseLegacySwingHtmlFont,
  stripLegacySwingHtml,
} from './legacy-swing-html';

export class BSBLabel extends BSBWidget {
  /** Text displayed by the label widget. */
  label = 'label';
  /** Font used to render the label text. */
  font: BSBFont = { name: 'Roboto', size: 12, style: 0 };

  override getPresetValue(): string | null {
    return null;
  }

  override setPresetValue(_val: string): void {}

  override collectReplacements(_unit: BSBCompilationUnit): void {}

  /**
   * Loads the label and its font, retaining an explicit font on a plain legacy label.
   * @throws If legacy label formatting competes with an explicit font or the XML is invalid.
   */
  loadFromXML(data: Element, context = new XmlLoadContext(data)): void {
    const versionAttr = data.getAttribute('version');
    const parsedVersion = versionAttr ? Number.parseInt(versionAttr, 10) : 1;
    const version = Number.isFinite(parsedVersion) ? parsedVersion : 1;
    const text = data.getTextString('label') ?? '';

    const fontElem = data.getElement('font');
    const label = version < 2 ? stripLegacySwingHtml(text) : text;
    if (version < 2 && fontElem && (label !== text || hasLegacySwingHtmlSize(text)))
      throw context.at(fontElem).error({
        code: 'conflict',
        message: 'Legacy label markup competes with an explicit font.',
        recovery: 'Keep either the legacy label markup or plain text and one font.',
      });

    this.loadFromXMLCommon(data, context);
    this.label = label;
    if (fontElem) this.font = loadFontFromXML(fontElem);
    else if (version < 2) this.font = parseLegacySwingHtmlFont(text);
  }
}
