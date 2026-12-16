import {
  getRuntimeScoreEventKey,
  restoreRuntimeScoreEvent,
} from '../score/runtime-score-provenance';
import { XmlLoadContext } from '../serialization/xml-load';
import { validateProcessorXml } from './xml-policy';
import { Element } from '../serialization/xml-reader';
import { Note } from '../sound-objects/note';
import type { FileSeekProvenance } from '../sound-objects/note';
import { NoteList } from '../sound-objects/note-list';
import type { CompileData } from '../compile-data';
import {
  getJavaRuntimeClient,
  type JavaRuntimeError,
  type JythonSerializedNote,
} from '../java-runtime';
import { NoteProcessor } from './note-processor';
import { NoteProcessorException } from './note-processor-exception';

const JAVA_TYPE = 'blue.noteProcessor.PythonProcessor';

interface NoteRenderMetadata {
  note: Note;
  fileSeekProvenance: FileSeekProvenance | undefined;
  trackInstrumentTarget: ReturnType<Note['getTrackInstrumentTarget']>;
  soundOccurrence: ReturnType<Note['getSoundOccurrence']>;
  startTime: number;
  deferredFileSeek: ReturnType<Note['getDeferredFileSeek']>;
}

function formatRuntimeError(message: string, error?: JavaRuntimeError): string {
  const baseMessage = error?.message?.trim().length ? error.message : message;
  if (error?.line == null) {
    return baseMessage;
  }

  if (error.column == null) {
    return `${baseMessage} (line ${error.line})`;
  }

  return `${baseMessage} (line ${error.line}, column ${error.column})`;
}

function serializeNoteList(notes: NoteList): {
  serialized: JythonSerializedNote[];
  renderMetadataById: Map<string, NoteRenderMetadata>;
} {
  const serialized: JythonSerializedNote[] = [];
  const renderMetadataById = new Map<string, NoteRenderMetadata>();

  for (const [index, note] of [...notes].entries()) {
    const pfields: string[] = [];
    for (let i = 1; i <= note.getPCount(); i++) {
      pfields.push(note.getPField(i) ?? '');
    }

    const fileSeekProvenance = note.getFileSeekProvenance();
    const trackInstrumentTarget = note.getTrackInstrumentTarget();
    const soundOccurrence = note.getSoundOccurrence();
    const deferredFileSeek = note.getDeferredFileSeek();
    const renderMetadataId = fileSeekProvenance
      ? `file-seek-${index}`
      : trackInstrumentTarget ||
          soundOccurrence ||
          deferredFileSeek ||
          getRuntimeScoreEventKey(note)
        ? `render-note-${index}`
        : undefined;
    if (renderMetadataId) {
      renderMetadataById.set(renderMetadataId, {
        fileSeekProvenance,
        trackInstrumentTarget,
        soundOccurrence,
        startTime: note.getStartTime(),
        note,
        deferredFileSeek,
      });
    }

    serialized.push({
      pfields,
      subjectiveDuration: note.getSubjectiveDuration(),
      tied: note.isTiedNote(),
      ...(renderMetadataId ? { renderMetadataId } : {}),
    });
  }

  return { serialized, renderMetadataById };
}

function deserializeNoteList(
  notes: JythonSerializedNote[],
  renderMetadataById: ReadonlyMap<string, NoteRenderMetadata>,
): NoteList {
  const noteList = new NoteList();
  const copies = new Map<Note, number>();

  for (const serialized of notes) {
    const count = Math.max(serialized.pfields.length, 3);
    const note = Note.createBlank(count);

    for (let i = 0; i < serialized.pfields.length; i++) {
      note.setPField(serialized.pfields[i] ?? '', i + 1);
    }

    note.setSubjectiveDuration(serialized.subjectiveDuration);
    note.setTied(serialized.tied);
    if (serialized.renderMetadataId) {
      const metadata = renderMetadataById.get(serialized.renderMetadataId);
      if (metadata) {
        const copyIndex = copies.get(metadata.note) ?? 0;
        copies.set(metadata.note, copyIndex + 1);
        restoreRuntimeScoreEvent(metadata.note, note, copyIndex);
        note.setFileSeekProvenance(metadata.fileSeekProvenance);
        note.setTrackInstrumentTarget(metadata.trackInstrumentTarget);
        note.setDeferredFileSeek(metadata.deferredFileSeek);
        if (metadata.soundOccurrence) {
          note.setSoundOccurrence({
            ...metadata.soundOccurrence,
            envelopeStart:
              metadata.soundOccurrence.envelopeStart +
              (metadata.soundOccurrence.groupId ? 0 : note.getStartTime() - metadata.startTime),
          });
        }
      }
    }
    noteList.add(note);
  }

  return noteList;
}

export const DEFAULT_PYTHON_PROCESSOR_CODE = `# Example: scale duration (p3) by 0.95 for each note
# for note in noteList:
#     p3 = float(note.getPField(3))
#     note.setPField(str(p3 * 0.95), 3)
`;

/** Delegates note-list transformations to a host-provided Jython runtime. */
export class PythonProcessor extends NoteProcessor {
  private code = '';

  /** Returns the Python source used to transform the note list. */
  getCode(): string {
    return this.code;
  }

  /** Sets the Python source sent to the Jython runtime. */
  setCode(code: string): void {
    this.code = code ?? '';
  }

  override process(notes: NoteList): NoteList {
    console.warn('PythonProcessor.process skipped: requires Java runtime');
    return notes;
  }

  /** Sends the current notes and Python code to the Jython client attached to the compilation. */
  override async processAsync(notes: NoteList, compileData?: CompileData): Promise<NoteList> {
    if (!compileData) {
      throw new NoteProcessorException('PythonProcessor requires a Java runtime session', -1);
    }

    const runtimeClient = getJavaRuntimeClient(compileData);
    if (!runtimeClient) {
      throw new NoteProcessorException('PythonProcessor requires a Java runtime session', -1);
    }

    const { serialized, renderMetadataById } = serializeNoteList(notes);
    const response = await runtimeClient.processJythonNoteList({
      code: this.code,
      notes: serialized,
    });

    if (!response.ok) {
      throw new NoteProcessorException(
        formatRuntimeError('Failed to evaluate PythonProcessor', response.error),
        -1,
      );
    }

    return deserializeNoteList(response.result?.notes ?? [], renderMetadataById);
  }

  override getDisplayName(): string {
    return 'PythonProcessor';
  }

  override deepCopy(): PythonProcessor {
    const copy = new PythonProcessor();
    copy.code = this.code;
    return copy;
  }

  override saveAsXML(): Element {
    const elem = new Element('noteProcessor');
    elem.setAttribute('type', JAVA_TYPE);
    elem.addElement('code').setText(this.code);
    return elem;
  }

  /** Reconstructs the Python processor from its Blue XML element, using the supplied diagnostic context when provided. */
  static loadFromXML(data: Element, context = new XmlLoadContext(data)): PythonProcessor {
    validateProcessorXml(data, 'PythonProcessor', context);
    const processor = new PythonProcessor();
    const code = data.getTextString('code');
    if (code !== null) {
      processor.code = code;
    }
    return processor;
  }
}
