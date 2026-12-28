import {
  BlueProject,
  formatOpcodeDefinitionSource,
  parseCsoundOpcodes,
  parseOpcodeXml,
  writeOpcodeXml,
  type ArrangementChange,
  type ArrangementPatch,
  type AutomationPointEdit,
  type AutomationRangePatch,
  type AutomationRangePreview,
  type BlueLiveBatch,
  type BlueLivePatch,
  type BlueLivePatternGridPatch,
  type BlueLivePianoRollPatch,
  type BlueX7Edit,
  type BsbEdit,
  type BsbInterface,
  type ClipsPianoRollPatch,
  type EffectEdit,
  type EffectTransfer,
  type HostSession,
  type JMaskDistribution,
  type JMaskGenerator,
  type JMaskParameter,
  type JMaskTable,
  type MeterBindingMap,
  type MidiInputPatch,
  type MidiInputSnapshot,
  type MixerEdit,
  type MixerEntryTransfer,
  type MixerMeterProfile,
  type MixerOutputChoice,
  type MixerRoutingIssue,
  type MixerSend,
  type MixerSendMoveChoice,
  type OpcodeDefinition,
  type OpcodeTransferBindings,
  type PatternGridPatch,
  type PatternSourceGridPatch,
  type PatternSourcePianoRollPatch,
  type PianoFieldDefinition,
  type PianoFieldValue,
  type PianoNoteDetails,
  type PianoNotePaste,
  type ProjectBindings,
  type ProjectCodePatch,
  type ProjectProperties,
  type ProjectPropertiesPatch,
  type ProjectOpcodeDefinitionPatch,
  type ProjectOpcodePatch,
  type ProjectOpcodeSource,
  type ProjectOpcodeState,
  type ScheduledScore,
  type ScratchPadPatch,
  type ScratchPadSnapshot,
  type ScoreTiming,
  type ScoreTimingPatch,
  type SendTransfer,
  type StandaloneCsdResult,
  type StructureEdit,
} from '@blue/project-wasm';

export async function check(bindings: ProjectBindings, host: HostSession, xml: string) {
  const project = new BlueProject(bindings);
  try {
    if (!project.load(xml, 'test.blue', 'test').ok) throw new Error('Bad input');
    const title: string = project.inspect().title;
    {
      const opcodeState: ProjectOpcodeState = project.projectOpcodeState();
      const { document, revision } = opcodeState;
      for (const field of ['tables', 'globalOrchestra', 'globalScore'] as const) {
        const code: ProjectCodePatch = {
          document,
          revision,
          field,
          text: project.projectCode(field),
        };
        const edited: boolean = project.applyProjectCode(code);
        void edited;
        // @ts-expect-error Project editor names are closed.
        project.applyProjectCode({ ...code, field: 'globalOrc' });
        // @ts-expect-error Clearing a source editor requires an empty string.
        project.applyProjectCode({ ...code, text: null });
      }
      const settings: ProjectProperties = project.projectProperties();
      const properties: ProjectPropertiesPatch = {
        document,
        revision,
        edit: {
          sampleRate: settings.sampleRate,
          diskUseZeroDb: true,
          clojureDependencies: [{ coordinates: 'demo/math', version: '1.0' }],
        },
      };
      const changedSettings: boolean = project.applyProjectProperties(properties);
      void changedSettings;
      // @ts-expect-error Preserve numeric text, including legacy strings.
      project.applyProjectProperties({ document, revision, edit: { sampleRate: 44100 } });
      // @ts-expect-error Machine preferences do not belong to the project.
      project.applyProjectProperties({ document, revision, edit: { audioDevice: 'default' } });
      const scratch: ScratchPadSnapshot = project.scratchPad();
      const scratchEdit: ScratchPadPatch = {
        document,
        revision,
        edit: { text: scratch.text, wordWrapEnabled: !scratch.wordWrapEnabled },
      };
      const changedScratch: boolean = project.applyScratchPad(scratchEdit);
      void changedScratch;
      // @ts-expect-error Scratch Pad notes must be text.
      project.applyScratchPad({ document, revision, edit: { text: null } });
      // @ts-expect-error Wrap is a boolean.
      project.applyScratchPad({ document, revision, edit: { wordWrapEnabled: 'false' } });
      const midi: MidiInputSnapshot = project.midiInput();
      const midiEdit: MidiInputPatch = {
        document,
        revision,
        edit: { keyMapping: 'TUNING_CPS', velocityMapping: 'AMP_0DBFS', scale: midi.scale },
      };
      const midiChanged: boolean = project.applyMidiInput(midiEdit);
      const [pitch, amplitude]: [number, number] = project.mapMidiInput(60, 100);
      const midiTarget: number = project.midiInputTarget();
      void [midiChanged, pitch, amplitude, midiTarget];
      // @ts-expect-error MIDI mapping labels are closed.
      project.applyMidiInput({ ...midiEdit, edit: { keyMapping: 'Direct Channel' } });
      // @ts-expect-error Authored constants retain their text.
      project.applyMidiInput({ ...midiEdit, edit: { ampConstant: 0.25 } });
      const live = project.blueLive();
      const liveEdit: BlueLivePatch = {
        document: live.document,
        revision: live.revision,
        edit: { kind: 'create', slot: { column: 0, row: 0 } },
      };
      const changedLive: boolean = project.applyBlueLive(liveEdit);
      const slot = { column: 0, row: 0 };
      project.applyBlueLive({
        ...liveEdit,
        edit: { kind: 'createSoundObject', slot, objectType: 'pianoRoll', expectedId: null },
      });
      project.applyBlueLive({
        ...liveEdit,
        edit: { kind: 'replaceFromXml', slot, xml: '<soundObject/>', expectedId: 'cell' },
      });
      project.applyBlueLive({ ...liveEdit, edit: { kind: 'rename', id: 'cell', name: 'Phrase' } });
      project.applyBlueLive({ ...liveEdit, edit: { kind: 'cut', id: 'cell' } });
      project.applyBlueLive({
        ...liveEdit,
        edit: { kind: 'setScriptText', id: 'cell', text: 'notes = []' },
      });
      const liveScript: string | null | undefined = live.cells[0]?.scriptText;
      void liveScript;
      project.applyBlueLive({
        ...liveEdit,
        // @ts-expect-error Replacing an occupied Live cell requires its captured identity.
        edit: { kind: 'createSoundObject', slot, objectType: 'pianoRoll' },
      });
      const liveGrid = project.blueLivePatternGrid(slot, 'cell');
      const liveGridChange: BlueLivePatternGridPatch = {
        document: live.document,
        revision: live.revision,
        slot,
        target: liveGrid.id,
        op: { type: 'setRowMute', row: 0, muted: true },
      };
      const changedGrid: boolean = project.applyBlueLivePatternGrid(liveGridChange);
      void changedGrid;
      // @ts-expect-error A Live grid needs its slot.
      project.applyBlueLivePatternGrid({
        document,
        revision,
        target: 'cell',
        op: liveGridChange.op,
      });
      // @ts-expect-error A Live grid cannot edit a placement.
      project.applyPatternGrid(liveGridChange);
      const liveRoll = project.blueLivePianoRoll(slot, 'cell');
      const liveRollChange: BlueLivePianoRollPatch = {
        document: live.document,
        revision: live.revision,
        slot,
        target: 'cell',
        op: { type: 'setSnap', enabled: liveRoll.snapEnabled, value: liveRoll.snapValue },
      };
      const changedLiveRoll: boolean = project.applyBlueLivePianoRoll(liveRollChange);
      void changedLiveRoll;
      // @ts-expect-error A Blue Live address needs the object ID as well as the slot.
      project.applyBlueLivePianoRoll({ document, revision, slot, op: liveRollChange.op });
      // @ts-expect-error Placed rolls cannot accept Blue Live patches.
      project.applyPianoRoll(liveRollChange);
      // @ts-expect-error A Blue Live cell is not a Clips bin.
      project.applyClipsPianoRoll(liveRollChange);
      const liveBatch: BlueLiveBatch = project.prepareBlueLiveTrigger({ kind: 'enabled' });
      void [changedLive, liveBatch];
      // @ts-expect-error Selection is by a persistent Live object ID.
      project.prepareBlueLiveTrigger({ kind: 'selected', row: 0 });
      const { document: clipsDocument, revision: gridRevision } = project.clipsSnapshot();
      const bin = { sceneId: 's', groupId: 'g', trackId: 't' };
      const clipText: string = project.clipsClipText(bin, 'c');
      const gridPatch = { document: clipsDocument, revision: gridRevision };
      const phrase = project.clipsPianoRoll(bin, 'c');
      const rollChange: ClipsPianoRollPatch = {
        ...gridPatch,
        slot: bin,
        target: 'c',
        op: { type: 'setSnap', enabled: phrase.snapEnabled, value: phrase.snapValue },
      };
      const changedPhrase: boolean = project.applyClipsPianoRoll(rollChange);
      void changedPhrase;
      // @ts-expect-error A clip ID alone cannot address a bin roll.
      project.applyClipsPianoRoll({ ...gridPatch, target: 'c', op: rollChange.op });
      // @ts-expect-error A bin edit cannot be submitted as a placed roll.
      project.applyPianoRoll(rollChange);
      // @ts-expect-error A bin address cannot also identify a Pattern row.
      project.applyPatternSourcePianoRoll({ ...rollChange, row: 'r' });
      const clipChanged: boolean = project.applyClips({
        ...gridPatch,
        op: { type: 'setClipText', slot: bin, clipId: 'c', text: clipText },
      });
      void clipChanged;
      project.applyClips({
        ...gridPatch,
        op: { type: 'setStop', slot: bin, expected: { kind: 'keep' } },
      });
      project.applyClips({
        ...gridPatch,
        // @ts-expect-error A clip expectation needs its occupant identity.
        op: { type: 'clearCell', slot: bin, expected: { kind: 'clip' } },
      });
      project.applyClips({
        ...gridPatch,
        op: {
          type: 'pasteClip',
          slot: bin,
          expected: { kind: 'keep' },
          xml: project.copyClipXml(bin, 'c'),
          mode: 'loop',
        },
      });
      const clipKey: string | undefined = project.prepareClipScore().clips[0]?.events[0]?.key;
      void clipKey;
      const placementPreview = project.previewClipsPlacement({ sceneId: 's', startBeat: 0 });
      project.applyClipsPlacement(placementPreview.patch);
      // @ts-expect-error Only the captured patch is valid input.
      project.applyClipsPlacement(placementPreview);
      project.applyClips({
        ...gridPatch,
        op: {
          type: 'pasteLibraryClip',
          slot: bin,
          expected: { kind: 'keep' },
          source: { type: 'projectDefinition', definitionId: 'd', linked: false },
        },
      });
      project.applyClips({
        ...gridPatch,
        op: { type: 'copyScoreClip', slot: bin, expected: { kind: 'keep' }, source: 'placement' },
      });
      project.applyClips({
        ...gridPatch,
        op: {
          type: 'copyClip',
          source: bin,
          clipId: 'c',
          destination: { ...bin, sceneId: 't' },
          expected: { kind: 'stop' },
        },
      });
      // @ts-expect-error A placement must identify its scene.
      project.previewClipsPlacement({ startBeat: 2 });
      const timing: ScoreTiming = project.scoreTiming();
      const tempo: ScoreTimingPatch = {
        document,
        revision,
        edit: { type: 'replaceTempo', points: timing.tempoPoints },
      };
      project.applyScoreTiming({
        ...tempo,
        edit: {
          type: 'setRuler',
          primary: 'SMPTE',
          secondary: 'TIME',
          secondaryEnabled: true,
          frameRate: 29.97,
          dropFrame: true,
        },
      });
      project.applyScoreTiming({
        ...tempo,
        edit: { type: 'setSmpteFormat', frameRate: 24, dropFrame: false },
      });
      // @ts-expect-error The rate and counting mode must be selected together.
      project.applyScoreTiming({ ...tempo, edit: { type: 'setSmpteFormat', frameRate: 24 } });
      const changedTiming: boolean = project.applyScoreTiming(tempo);
      void changedTiming;
      project.applyScoreTiming({
        ...tempo,
        edit: { type: 'replaceMeters', entries: timing.meters },
      });
      project.applyScoreTiming({ ...tempo, edit: { type: 'setTempoEnabled', enabled: true } });
      project.applyScoreTiming({ ...tempo, edit: { type: 'setTempoVisible', visible: true } });
      project.applyScoreTiming({ ...tempo, edit: { type: 'setTempoRowVisible', visible: false } });
      project.applyScoreTiming({ ...tempo, edit: { type: 'setMeterVisible', visible: false } });
      // @ts-expect-error Scalar timing flags use booleans, not strings.
      project.applyScoreTiming({ ...tempo, edit: { type: 'setTempoEnabled', enabled: 'true' } });
      project.applyScoreTiming({
        ...tempo,
        // @ts-expect-error Curves use the public wire enum.
        edit: { type: 'replaceTempo', points: [{ beat: 0, bpm: 60, curve: 'step' }] },
      });
      // @ts-expect-error Meter entries use named fields rather than tuples.
      project.applyScoreTiming({ ...tempo, edit: { type: 'replaceMeters', entries: [[1, 4, 4]] } });
      const opcode = opcodeState.opcodes[0];
      const destination = { document, revision, id: opcode.id };
      const style: 'CLASSIC' | 'MODERN' = opcode.style;
      const signature: [string, string, string] = [opcode.name, opcode.outTypes, opcode.inputs];
      const both: ProjectOpcodePatch = {
        ...destination,
        code: opcode.code,
        comments: opcode.comments,
      };
      const committed: boolean = project.applyProjectOpcode(both);
      const source: ProjectOpcodeSource = {
        name: opcode.name,
        style,
        outTypes: opcode.outTypes,
        inputs: opcode.inputs,
        code: opcode.code,
      };
      const formatted: string = project.formatProjectOpcodeSource(source);
      void [signature, committed, formatted];
      // @ts-expect-error Code is required for formatting, even when empty
      project.formatProjectOpcodeSource({ name: opcode.name, style, outTypes: '', inputs: '' });
      // @ts-expect-error Select the declaration fields first, omitting identity and comments
      project.formatProjectOpcodeSource(opcode);
      // @ts-expect-error Preview has the declaration fields
      project.formatProjectOpcodeSource({ ...source, comments: '' });
      project.applyProjectOpcode({ ...destination, code: '' });
      project.applyProjectOpcode({ ...destination, comments: '' });
      // @ts-expect-error At least one text field is required
      project.applyProjectOpcode(destination);
      // @ts-expect-error Use an empty string to clear text
      project.applyProjectOpcode({ ...destination, code: null });
      // @ts-expect-error The text patch accepts only code and comments
      project.applyProjectOpcode({ ...destination, code: '', outTypes: 'a' });

      const owner = { document, revision };
      const definition: ProjectOpcodeDefinitionPatch = {
        ...owner,
        edit: { kind: 'edit', id: opcode.id, name: 'AnotherUDO', inputs: 'ak', outTypes: 'a' },
      };
      const definitionChanged: boolean = project.applyProjectOpcodeDefinition(definition);
      void definitionChanged;
      project.applyProjectOpcodeDefinition({ ...owner, edit: { kind: 'add' } });
      project.applyProjectOpcodeDefinition({
        ...owner,
        edit: { kind: 'convert', id: opcode.id, style },
      });
      // @ts-expect-error A conversion needs an explicit destination style
      project.applyProjectOpcodeDefinition({ ...owner, edit: { kind: 'convert', id: opcode.id } });
      project.applyProjectOpcodeDefinition({
        ...owner,
        edit: { kind: 'add', style: 'CLASSIC', after: opcode.id },
      });
      project.applyProjectOpcodeDefinition({
        ...owner,
        edit: { kind: 'duplicate', id: opcode.id },
      });
      project.applyProjectOpcodeDefinition({
        ...owner,
        edit: { kind: 'move', id: opcode.id, to: 0 },
      });
      const selectedUdos = [opcode.id] as const;
      project.applyProjectOpcodeDefinition({
        ...owner,
        edit: { kind: 'moveMany', ids: selectedUdos, direction: 'down' },
      });
      project.applyProjectOpcodeDefinition({
        ...owner,
        edit: { kind: 'removeMany', ids: selectedUdos },
      });
      project.applyProjectOpcodeDefinition({
        ...owner,
        // @ts-expect-error Move groups only up or down.
        edit: { kind: 'moveMany', ids: selectedUdos, direction: 'left' },
      });
      project.applyProjectOpcodeDefinition({
        ...owner,
        // @ts-expect-error UDO targets use opaque strings.
        edit: { kind: 'removeMany', ids: [1] },
      });
      project.applyProjectOpcodeDefinition({ ...owner, edit: { kind: 'remove', id: opcode.id } });
      // @ts-expect-error A definition edit requires one authored field
      project.applyProjectOpcodeDefinition({ ...owner, edit: { kind: 'edit', id: opcode.id } });
      project.applyProjectOpcodeDefinition({
        ...owner,
        // @ts-expect-error The active style is selected at creation
        edit: { kind: 'edit', id: opcode.id, style },
      });
      // @ts-expect-error Structural commands use opaque IDs
      project.applyProjectOpcodeDefinition({ ...owner, edit: { kind: 'add', after: 0 } });
      project.applyProjectOpcodeDefinition({
        ...owner,
        // @ts-expect-error Move destinations are numeric slots
        edit: { kind: 'move', id: opcode.id, to: '0' },
      });
    }
    {
      const { document, revision } = project.patch(null, {});
      project.applyArrangement({ document, revision, op: { type: 'addPython' } });
      project.applyArrangement({ document, revision, op: { type: 'addJavaScript' } });
      project.applyArrangement({
        document,
        revision,
        // @ts-expect-error New scripts are assigned an identity by the document.
        op: { type: 'addPython', target: 'existing' },
      });
      // @ts-expect-error Source is edited through an instrument patch.
      project.applyArrangement({ document, revision, op: { type: 'addJavaScript', text: '123' } });
      const created = project.applyArrangement({ document, revision, op: { type: 'addBlueX7' } });
      if (created?.action === 'add') {
        const target = created.target;
        const edits: readonly BlueX7Edit[] = [
          { type: 'setControl', key: 'common.algorithm', value: 5 },
          { type: 'setEnvelopePoint', operator: 0, stage: 0, rate: 82, level: 73 },
          { type: 'setEnvelopePoint', operator: null, stage: 0, rate: 83, level: 54 },
          { type: 'resetControl', key: 'common.algorithm' },
          { type: 'resetVoice' },
          { type: 'importSysex', bytes: [240, 67] },
          { type: 'importSysex', bytes: [240, 67], slot: 0 },
        ];
        for (const edit of edits) {
          const change = project.applyArrangement({
            document,
            revision: project.revision(),
            op: { type: 'blueX7', target, edit },
          });
          if (change?.action === 'blueX7') {
            const owner: string = change.target;
            void owner;
          }
        }
        project.applyArrangement({
          document,
          revision,
          // @ts-expect-error A voice edit needs an assignment target
          op: { type: 'blueX7', edit: { type: 'resetVoice' } },
        });
      }
      project.applyArrangement({
        document,
        revision,
        // @ts-expect-error Creation allocates a new assignment
        op: { type: 'addBlueX7', target: 'existing' },
      });
      const wrongOperator: BlueX7Edit = {
        type: 'setEnvelopePoint',
        // @ts-expect-error Operator indexes are numeric
        operator: '1',
        stage: 0,
        rate: 0,
        level: 0,
      };
      // @ts-expect-error SysEx bytes use JSON numbers
      const wrongBytes: BlueX7Edit = { type: 'importSysex', bytes: 'voice.syx' };
      // @ts-expect-error Restore is private to project history
      const undo: BlueX7Edit = { type: 'restore', key: 'common.algorithm' };
      void [wrongOperator, wrongBytes, undo];
    }
    {
      const [instrument] = project.instrumentTargets();
      const state: ProjectOpcodeState = project.instrumentOpcodeState(instrument.id);
      const {
        document,
        revision,
        opcodes: [opcode],
      } = state;
      project.applyArrangement({ document, revision, op: { type: 'addBsb' } });
      const converted = project.applyArrangement({
        document,
        revision,
        op: { type: 'convertGenericToBsb', target: instrument.id },
      });
      if (converted?.action === 'convert') {
        const owner: string = converted.target;
        void owner;
      }
      // @ts-expect-error Conversion requires an assignment target
      project.applyArrangement({ document, revision, op: { type: 'convertGenericToBsb' } });
      project.applyArrangement({
        document,
        revision,
        // @ts-expect-error Creation allocates a new assignment
        op: { type: 'addBsb', target: instrument.id },
      });
      project.applyArrangement({
        document,
        revision,
        op: { type: 'replaceWithGeneric', target: instrument.id },
      });
      project.applyArrangement({
        document,
        revision,
        op: { type: 'importInstrument', insertAfter: instrument.id, xml: '' },
      });
      // @ts-expect-error Replacement needs a stable assignment key
      project.applyArrangement({ document, revision, op: { type: 'replaceWithGeneric' } });
      // @ts-expect-error Import requires a row anchor
      project.applyArrangement({ document, revision, op: { type: 'importInstrument', xml: '' } });
      const patch: ArrangementPatch = {
        document,
        revision,
        op: {
          type: 'opcode',
          target: instrument.id,
          edit: { kind: 'edit', id: opcode.id, code: '' },
        },
      };
      const change: ArrangementChange | null = project.applyArrangement(patch);
      if (change?.action === 'opcode') {
        const target: string = change.target;
        void target;
      }
      // @ts-expect-error An opaque assignment target is required
      project.instrumentOpcodeState(1);
      project.applyArrangement({
        document,
        revision,
        // @ts-expect-error The assignment target and local UDO target serve different roles
        op: { type: 'opcode', edit: { kind: 'remove', id: opcode.id } },
      });
    }
    {
      const master = project.mixerSnapshot().channels.find(({ kind }) => kind === 'master')!;
      const target = master.pre[0].id;
      const state: ProjectOpcodeState = project.effectOpcodeState(target);
      const {
        document,
        revision,
        opcodes: [opcode],
      } = state;
      const {
        interface: _interface,
        udoCode: _udoCode,
        ...definition
      } = project.effectSnapshot(target);
      const edits: readonly EffectEdit[] = [
        { type: 'definition', ...definition },
        { type: 'opcode', edit: { kind: 'convert', id: opcode.id, style: 'MODERN' } },
      ];
      const changed: boolean = project.applyMixer({
        document,
        revision,
        op: { type: 'editEffect', target, edits },
      });
      void changed;
      // @ts-expect-error An effect target is an opaque entry key
      project.effectOpcodeState(0);
      // @ts-expect-error Each opcode edit is a named command
      const malformed: EffectEdit = { type: 'opcode', edit: ['remove', opcode.id] };
      void malformed;
    }
    const undo = project.edit({ title });
    project.edit(undo);
    const {
      document: automationDocument,
      revision: automationRevision,
      layers,
      parameters,
    } = project.automationSnapshot();
    const { owner, id, mixerChannel, mixerEntryIndex, semanticGroup } = parameters[0];
    const location: [string | null, number | null, string | null] = [
      mixerChannel,
      mixerEntryIndex,
      semanticGroup,
    ];
    void location;
    const row = { document: automationDocument, revision: automationRevision, layer: layers[0].id };
    project.applyAutomation({ ...row, op: { type: 'assign', id, owner, enable: true } });
    project.applyAutomation({ ...row, op: { type: 'move', id, owner, from: layers[1].id } });
    project.applyAutomation({ ...row, op: { type: 'remove', id, owner } });
    project.applyAutomation({ ...row, op: { type: 'select', id, owner } });
    project.applyAutomation({ ...row, op: { type: 'color', id, owner, color: 123 } });
    project.applyAutomation({ ...row, op: { type: 'clear' } });
    project.applyAutomation({ ...row, op: { type: 'cleanup' } });
    const points: AutomationPointEdit[] = [
      { type: 'insertPoint', id, owner, index: 1, time: 2, value: 0.19 },
      { type: 'movePoint', id, owner, index: 1, time: 3, value: 0.25 },
      { type: 'deletePoint', id, owner, index: 1 },
      { type: 'moveRange', id, owner, start: 1, end: 2, delta: 1 },
      { type: 'scaleRange', id, owner, start: 1, end: 2, anchor: 1, factor: 2 },
      { type: 'shiftRangeValues', id, owner, start: 1, end: 2, delta: 0.25 },
    ];
    for (const op of points) {
      const preview: [number, number][] = project.previewAutomationPoints({ ...row, op });
      void preview;
      project.applyAutomation({ ...row, op });
    }
    // @ts-expect-error A move must identify the captured authored point
    project.applyAutomation({ ...row, op: { type: 'movePoint', id, owner, time: 1, value: 0 } });
    // @ts-expect-error Preview accepts point edits only
    project.previewAutomationPoints({ ...row, op: { type: 'clear' } });
    // @ts-expect-error Missing owner
    project.applyAutomation({ ...row, op: { type: 'assign', id, enable: true } });
    // @ts-expect-error Trusted inverses are private
    project.applyAutomation({ ...row, op: { type: 'restore' } });
    const joint: AutomationRangePatch = {
      document: automationDocument,
      revision: automationRevision,
      start: 1,
      end: 4,
      rows: [{ layer: layers[0].id, lines: [{ owner, id }] }],
      placements: [],
      transform: { type: 'move', delta: 1 },
    };
    const geometry: AutomationRangePreview = project.previewAutomationRange(joint);
    void geometry;
    project.applyAutomationRange(joint);
    project.applyAutomationRange({
      ...joint,
      transform: { type: 'scale', edge: 'right', factor: 2 },
    });
    // @ts-expect-error The opposite edge of the captured span is the only scale anchor
    project.applyAutomationRange({ ...joint, transform: { type: 'scale', anchor: 3, factor: 2 } });
    const mixer = project.mixerSnapshot();
    const profile: MixerMeterProfile = mixer.meterProfile;
    const lanes: number | null = mixer.outputChannels;
    void lanes;
    const channel = mixer.channels[0];
    const entry = channel.pre[0];
    const choices: MixerOutputChoice[] = channel.outputChoices;
    const issue: MixerRoutingIssue | null = channel.outputIssue;
    const output: string = channel.output;
    const destination: string | null = channel.outputTarget;
    const subchannel = mixer.channels.find(({ kind }) => kind === 'submix');
    const effect: EffectTransfer = project.copyEffect(entry.id);
    const sendEntry = channel.pre.find((candidate) => candidate.send);
    const edits: MixerEdit[] = [
      { type: 'addSubchannel' },
      ...(subchannel
        ? ([
            { type: 'renameSubchannel', target: subchannel.id, name: 'Room' },
            { type: 'removeSubchannel', target: subchannel.id },
          ] satisfies MixerEdit[])
        : []),
      ...(choices[0]?.issue === null && destination !== null && issue === null && output
        ? ([{ type: 'setOutput', target: channel.id, destination }] satisfies MixerEdit[])
        : []),
      { type: 'setEnabled', enabled: !mixer.enabled },
      { type: 'setMetersEnabled', enabled: !mixer.metersEnabled },
      { type: 'setMeterProfile', profile },
      { type: 'setExtraRenderTime', beats: mixer.extraRenderTime + 0.5 },
      { type: 'renameGroup', association: channel.groupAssociation ?? 'group', name: 'Rhythm' },
      { type: 'setChannelGates', target: channel.id, muted: true, solo: false },
      { type: 'setChannelLevel', target: channel.id, level: -12 },
      { type: 'setPanningEnabled', enabled: !mixer.panningEnabled },
      { type: 'setPanLaw', db: mixer.panLawDb },
      { type: 'setPanBoost', enabled: !mixer.panOffCenterBoost },
      { type: 'setPanMode', target: channel.id, mode: channel.panMode },
      { type: 'setPanValue', target: channel.id, control: 'position', value: channel.pan },
      { type: 'setPanValue', target: channel.id, control: 'width', value: channel.panWidth },
      { type: 'setPanValue', target: channel.id, control: 'left', value: channel.dualPanLeft },
      { type: 'setPanValue', target: channel.id, control: 'right', value: channel.dualPanRight },
      { type: 'setEntryEnabled', target: entry.id, enabled: !entry.enabled },
      { type: 'moveEntry', target: entry.id, tap: 'post', index: 0 },
      { type: 'moveEntryTo', target: entry.id, channel: channel.id, tap: 'post', index: 0 },
      { type: 'removeEntry', target: entry.id },
      {
        type: 'editEffect',
        target: entry.id,
        edits: [
          {
            type: 'definition',
            name: 'Gain',
            inputs: 2,
            outputs: 2,
            modern: false,
            code: '',
            comments: '',
          },
        ],
      },
      { type: 'addEffect', channel: channel.id, tap: 'pre', edits: [] },
      { type: 'duplicateEffect', target: entry.id },
      { type: 'pasteEffect', channel: channel.id, tap: 'post', effect },
      { type: 'pasteEffectBefore', channel: channel.id, tap: 'pre', before: entry.id, effect },
      { type: 'pasteEffect', channel: channel.id, tap: 'pre', after: entry.id, effect },
    ];
    if (subchannel && sendEntry?.send) {
      const send: MixerSend = sendEntry.send;
      const transfer: SendTransfer = project.copySend(sendEntry.id);
      const entries: readonly MixerEntryTransfer[] = [
        { type: 'effect', effect },
        { type: 'send', send: transfer },
      ];
      const paste = {
        type: 'pasteChainEntries',
        channel: channel.id,
        tap: 'pre',
        entries,
      } as const;
      edits.push(paste, { ...paste, after: null }, { ...paste, after: entry.id });
      // @ts-expect-error The tag determines the required transfer.
      edits.push({ ...paste, entries: [{ type: 'effect', send: transfer }] });
      // @ts-expect-error Nested entries must be tagged objects.
      edits.push({ ...paste, entries: [effect, transfer] });
      // @ts-expect-error The anchor is an entry key.
      edits.push({ ...paste, after: 0 });
      const moveChoices: MixerSendMoveChoice[] = project.mixerSendMoveChoices(sendEntry.id);
      const move = moveChoices.find(({ issue }) => issue === null);
      edits.push(
        { type: 'addSend', channel: channel.id, tap: 'pre', destination: subchannel.id },
        { type: 'setSendDestination', target: sendEntry.id, destination: subchannel.id },
        { type: 'setSendAmount', target: sendEntry.id, amount: send.amount },
        { type: 'duplicateSend', target: sendEntry.id },
        { type: 'pasteSend', channel: channel.id, tap: 'pre', after: sendEntry.id, send: transfer },
      );
      if (move)
        edits.push({ type: 'moveSend', target: sendEntry.id, channel: move.id, tap: 'post' });
      // @ts-expect-error a transfer is detached and read-only
      transfer.destination = subchannel.id;
    }
    const mixerPatch = project.patch(null, {});
    for (const op of edits) {
      const accepted: boolean = project.applyMixer({
        document: mixerPatch.document,
        revision: project.revision(),
        op,
      });
      if (accepted && op.type === 'setChannelLevel' && channel.levelAutomated)
        throw new Error('A manual change must not replace automation');
    }
    // @ts-expect-error add allocates its own identity and name
    edits.push({ type: 'addSubchannel', name: 'Room' });
    // @ts-expect-error rename requires a name
    edits.push({ type: 'renameSubchannel', target: channel.id });
    // @ts-expect-error remove takes a channel key, not an index
    edits.push({ type: 'removeSubchannel', index: 0 });
    // @ts-expect-error output assignment must supply a destination key
    edits.push({ type: 'setOutput', target: channel.id, output: 'Master' });
    // @ts-expect-error private routing inverse
    edits.push({ type: 'restoreSubchannel', target: channel.id });
    // @ts-expect-error add requires a destination key
    edits.push({ type: 'addSend', channel: channel.id, tap: 'pre' });
    // @ts-expect-error move requires an eligible owner key and tap
    edits.push({ type: 'moveSend', target: entry.id, channel: channel.id });
    // @ts-expect-error destination changes use a key
    edits.push({ type: 'setSendDestination', target: entry.id, name: 'Room' });
    // @ts-expect-error manual amounts must be numeric
    edits.push({ type: 'setSendAmount', target: entry.id, amount: '0.27' });
    // @ts-expect-error paste requires a send transfer
    edits.push({ type: 'pasteSend', channel: channel.id, tap: 'pre', send: effect });
    // @ts-expect-error private send inverse
    edits.push({ type: 'restoreSendAmount', target: entry.id, amount: 0.27 });
    // @ts-expect-error a strip level must be numeric
    edits.push({ type: 'setChannelLevel', target: channel.id, level: '-12' });
    // @ts-expect-error panning enablement takes a boolean
    edits.push({ type: 'setPanningEnabled', enabled: 1 });
    // @ts-expect-error unsupported pan law
    edits.push({ type: 'setPanLaw', db: -1 });
    // @ts-expect-error boost takes a boolean
    edits.push({ type: 'setPanBoost', enabled: 'true' });
    // @ts-expect-error mono layout is observed rather than an authored mode
    edits.push({ type: 'setPanMode', target: channel.id, mode: 'monoPan' });
    // @ts-expect-error unknown pan control
    edits.push({ type: 'setPanValue', target: channel.id, control: 'center', value: 0.5 });
    // @ts-expect-error pan values must be numeric
    edits.push({ type: 'setPanValue', target: channel.id, control: 'position', value: '0.5' });
    // @ts-expect-error private inverse type
    edits.push({ type: 'restorePanValue', target: channel.id, control: 'width', value: 0.5 });
    // @ts-expect-error bypass takes a boolean
    edits.push({ type: 'setEnabled', enabled: 1 });
    // @ts-expect-error meter enablement takes a boolean
    edits.push({ type: 'setMetersEnabled', enabled: 'true' });
    // @ts-expect-error profiles use one of the five supported keys
    edits.push({ type: 'setMeterProfile', profile: 'unrecognized' });
    // @ts-expect-error public edits use named fields
    edits.push(['setMeterProfile', 'k14-rms-peak']);
    // @ts-expect-error extra fields are rejected
    edits.push({ type: 'setMeterProfile', profile: 'k14-rms-peak', restore: true });
    // @ts-expect-error meter history inverses are private
    edits.push({ type: 'restoreMeterProfile', profile: 'k14-rms-peak' });
    // @ts-expect-error tail time uses beats
    edits.push({ type: 'setExtraRenderTime', seconds: 0.75 });
    // @ts-expect-error group operations require an association
    edits.push({ type: 'renameGroup', name: 'Rhythm' });
    // @ts-expect-error a supplied solo flag cannot be null
    edits.push({ type: 'setChannelGates', target: channel.id, solo: null });
    // @ts-expect-error entry bypass takes a boolean
    edits.push({ type: 'setEntryEnabled', target: entry.id, enabled: 'true' });
    // @ts-expect-error chain taps must be pre or post
    edits.push({ type: 'moveEntry', target: entry.id, tap: 'tail', index: 0 });
    // @ts-expect-error a positioned transfer needs a destination channel
    edits.push({ type: 'moveEntryTo', target: entry.id, tap: 'pre', index: 0 });
    // @ts-expect-error a positioned transfer needs an insertion slot
    edits.push({ type: 'moveEntryTo', target: entry.id, channel: channel.id, tap: 'pre' });
    // @ts-expect-error removal requires an entry key
    edits.push({ type: 'removeEntry', index: 0 });
    // @ts-expect-error internal effect restores cannot be replayed by the public API
    edits.push({ type: 'editEffect', target: entry.id, edits: [{ type: 'restore' }] });
    // @ts-expect-error add requires an explicit edit list
    edits.push({ type: 'addEffect', channel: channel.id, tap: 'pre' });
    // @ts-expect-error duplicate requires an entry key
    edits.push({ type: 'duplicateEffect', channel: channel.id });
    // @ts-expect-error before-placement requires an explicit entry key
    edits.push({ type: 'pasteEffectBefore', channel: channel.id, tap: 'pre', effect });
    // @ts-expect-error the paste anchor is a stable entry key
    edits.push({ type: 'pasteEffect', channel: channel.id, tap: 'pre', after: 0, effect });
    // @ts-expect-error the transfer uses named fields and a checked version
    edits.push({ type: 'pasteEffect', channel: channel.id, tap: 'pre', effect: [1, '<effect/>'] });
    edits.push({
      type: 'pasteEffect',
      channel: channel.id,
      tap: 'pre',
      // @ts-expect-error unknown transfer version
      effect: { ...effect, version: 2 },
    });
    edits.push({
      type: 'pasteEffect',
      channel: channel.id,
      tap: 'pre',
      // @ts-expect-error a subchannel key must accompany each target name
      effect: { ...effect, channelTargets: [{ name: 'Bus' }] },
    });
    // @ts-expect-error the insertion inverse is private
    edits.push({ type: 'detach', key: entry.id });

    for (const { target } of project.scoreTimeline()[0].layers[0].objects) {
      if (target !== null) project.patch(target, { scoreText: '' });
    }
    for (const { id, text } of project.scoreTargets()) {
      const patch = project.patch(id, { scoreText: text });
      if (patch.revision === project.revision()) project.applyPatch(patch);
      const { document, revision } = project.patch(id, {});
      const changed: boolean = project.applyPlacement({
        document,
        revision,
        target: id,
        op: { type: 'resizeRight', end: 4.5 },
      });
      if (changed && project.revision() === revision) throw new Error('Expected a new revision');
      project.applyPlacement({
        document,
        revision,
        target: id,
        // @ts-expect-error a left resize requires a local start beat
        op: { type: 'resizeLeft', end: 2 },
      });
    }
    for (const { id, kind, text } of project.instrumentTargets()) {
      if (kind === 'blue.orchestra.BlueSynthBuilder') {
        const surface: BsbInterface = project.bsbInterface(id);
        const { document, revision } = project.patch(null, {});
        const widget = surface.widgets[0];
        const bankCount: BsbEdit = {
          type: 'setProperty',
          widget: widget.id,
          property: { type: 'sliderCount', value: 3 },
        };
        project.applyArrangement({
          document,
          revision,
          op: { type: 'bsb', target: id, edit: bankCount },
        });
        const invalidCount: BsbEdit = {
          type: 'setProperty',
          widget: widget.id,
          // @ts-expect-error bank count must be numeric
          property: { type: 'sliderCount', value: '3' },
        };
        void invalidCount;
        for (const type of ['setX', 'setY'] as const) {
          const edit: BsbEdit = { type, widget: widget.id, value: 0.5 };
          project.applyArrangement({ document, revision, op: { type: 'bsb', target: id, edit } });
          // @ts-expect-error Single-axis edits take a numeric value.
          const invalidAxis: BsbEdit = { type, widget: widget.id, value: '0.5' };
          void invalidAxis;
        }
        if (widget?.kind.type === 'knob') {
          const edit: BsbEdit = {
            type: 'setValue',
            widget: widget.id,
            value: widget.kind.value,
          };
          project.applyArrangement({ document, revision, op: { type: 'bsb', target: id, edit } });
          // @ts-expect-error numeric widget values must be numbers
          const invalid: BsbEdit = { type: 'setValue', widget: widget.id, value: '0.5' };
          project.applyArrangement({
            document,
            revision,
            op: { type: 'bsb', target: id, edit: invalid },
          });
        }
        for (const { id: preset } of surface.presets) {
          const change = project.applyArrangement({
            document,
            revision: project.revision(),
            op: { type: 'bsb', target: id, edit: { type: 'recall', preset } },
          });
          if (change !== null && change.action !== 'bsb')
            throw new Error('Expected a control edit');
        }
      }
      if (text !== null) {
        const patch = project.patch(null, {
          instrument: { target: id, text, comment: '', globalOrc: 'giTest init 1', globalSco: '' },
        });
        const { document, revision } = patch;
        const clipboard = project.copyInstrument(id);
        const paste = project.applyArrangement({
          document,
          revision,
          op: { type: 'paste', insertAfter: id, clipboard },
        });
        if (paste !== null) {
          project.applyArrangement({
            document,
            revision: project.revision(),
            op: { type: 'renumber', target: paste.target, id: '7' },
          });
        }
        project.applyArrangement({
          document,
          revision,
          // @ts-expect-error internal restoration is not an authorable operation
          op: { type: 'restore', target: id },
        });
        project.applyArrangement({
          document,
          revision,
          // @ts-expect-error a paste requires a named clipboard payload
          op: { type: 'paste', clipboard: ['<instrument/>'] },
        });
      }
      // @ts-expect-error an instrument edit requires a target
      project.patch(null, { instrument: { text: '' } });
    }
    for (const layer of project.editableScoreLayers()) {
      const { document, revision } = project.patch(null, {});
      const [groupIndex, layerIndex] = layer.path;
      if (project.scoreTimeline()[groupIndex].layers[layerIndex].name === layer.name) {
        const changed: boolean = project.applyStructure({
          document,
          revision,
          op: { type: 'create', layer: layer.id, start: 0 },
        });
        if (changed && project.revision() === revision) throw new Error('Expected a new revision');
      }
      // @ts-expect-error creation requires a layer ID and start beat
      project.applyStructure({ document, revision, op: { type: 'create', target: layer.id } });
      // @ts-expect-error structural edits do not accept history-only operations
      project.applyStructure({ document, revision, op: { type: 'restore', target: layer.id } });
    }
    {
      const [group] = project.keyedScoreTimeline();
      const [layer] = group.layers;
      const [object] = layer.objects;
      const { document, revision } = project.patch(null, {});
      for (const target of [group.key, object.key]) {
        project.applyLayer({
          document,
          revision,
          target,
          op: { type: 'setDefaultHeight', index: 2 },
        });
      }
      const patternPatch = { document, revision, target: group.key };
      if (group.patternBeatsLength !== undefined) {
        const length: number = group.patternBeatsLength;
        const index: number = layer.activeSteps?.[0] ?? 0;
        const end: number = layer.patternEndBeat ?? 0;
        project.applyLayer({ ...patternPatch, op: { type: 'setPatternBeatsLength', length } });
        project.applyLayer({
          ...patternPatch,
          op: {
            type: 'setPatternCells',
            updates: [{ layer: layer.key, index, active: end === 0 }],
          },
        });
      }
      project.applyLayer({
        ...patternPatch,
        // @ts-expect-error Pattern cells require an explicit boolean state
        op: { type: 'setPatternCells', updates: [{ layer: layer.key, index: 0 }] },
      });
      project.applyLayer({
        ...patternPatch,
        // @ts-expect-error Step length is numeric
        op: { type: 'setPatternBeatsLength', length: '4' },
      });
      const ops: StructureEdit[] = [
        { type: 'createPianoRoll', layer: layer.key, start: 0 },
        { type: 'createPatternObject', layer: layer.key, start: 1.25 },
        { type: 'createPolyObject', layer: layer.key, start: 0 },
        { type: 'createComment', layer: layer.key, start: 0 },
        { type: 'createAudioFile', layer: layer.key, start: 0 },
        { type: 'createExternal', layer: layer.key, start: 0 },
        { type: 'createLineObject', layer: layer.key, start: 0 },
        { type: 'createZakLineObject', layer: layer.key, start: 0 },
        { type: 'createJMask', layer: layer.key, start: 0 },
        { type: 'createTrackerObject', layer: layer.key, start: 0 },
        { type: 'createPythonObject', layer: layer.key, start: 0 },
        { type: 'createJavaScriptObject', layer: layer.key, start: 0 },
        { type: 'addGroup', groupType: 'polyObject', index: 0 },
        { type: 'addGroup', groupType: 'track', index: 1 },
        { type: 'addGroup', groupType: 'patterns', index: 2 },
        { type: 'moveGroup', group: group.key, index: 0 },
        { type: 'renameGroup', group: group.key, name: 'Study' },
        { type: 'removeGroup', group: group.key },
        { type: 'addLayer', group: group.key, index: 0 },
        { type: 'moveLayer', layer: layer.key, index: 1 },
        { type: 'removeLayer', layer: layer.key },
        { type: 'addLayer', group: object.key, index: 0 },
        { type: 'removeLayers', layers: [layer.key], removeEmptyGroups: false },
        { type: 'delete', target: object.key },
      ];
      for (const op of ops) project.applyStructure({ document, revision, op });
      project.applyStructure({
        document,
        revision,
        // @ts-expect-error Adding a group requires a supported group type
        op: { type: 'addGroup', groupType: 'audio', index: 0 },
      });
      project.applyStructure({
        document,
        revision,
        // @ts-expect-error Layer insertion uses a named group key
        op: { type: 'addLayer', layer: layer.key, index: 1 },
      });
      project.applyStructure({
        document,
        revision,
        // @ts-expect-error Removing a range requires an explicit empty-group choice
        op: { type: 'removeLayers', layers: [layer.key] },
      });
      project.applyStructure({
        document,
        revision,
        // @ts-expect-error A created PianoRoll needs an authored start
        op: { type: 'createPianoRoll', layer: layer.key },
      });
    }
    for (const { id, height, defaultHeight, muteSoloAuthority } of project.scoreLayerTargets()) {
      const { document, revision } = project.patch(null, {});
      const patch = { document, revision, target: id };
      if (defaultHeight !== null) {
        const changed: boolean = project.applyLayer({
          ...patch,
          op: { type: 'setHeight', height },
        });
        if (changed) throw new Error('Reapplying the same height changed the project');
      }
      if (muteSoloAuthority !== 'unlinkedAudio') {
        project.applyLayer({ ...patch, op: { type: 'setSolo', solo: true } });
      }
      project.applyLayer({ ...patch, op: { type: 'applyColorToAllClips' } });
      // @ts-expect-error Propagation uses the current layer color
      project.applyLayer({ ...patch, op: { type: 'applyColorToAllClips', color: 123 } });
      project.applyLayer({
        ...patch,
        op: { type: 'setHeights', updates: [{ target: id, height }] },
      });
      project.applyLayer({ ...patch, op: { type: 'resetHeights', layers: [id] } });
      // @ts-expect-error A batch update requires named fields
      project.applyLayer({ ...patch, op: { type: 'setHeights', updates: [[id, height]] } });
      // @ts-expect-error A reset requires layer keys
      project.applyLayer({ ...patch, op: { type: 'resetHeights', layers: [1] } });
      // @ts-expect-error The group default uses a preset index
      project.applyLayer({ ...patch, op: { type: 'setDefaultHeight', height } });
      // @ts-expect-error the height must be in logical pixels
      project.applyLayer({ ...patch, op: { type: 'setHeight', height: '44' } });
      // @ts-expect-error layer operations cannot restore history records
      project.applyLayer({ ...patch, op: { type: 'restore' } });
    }
    const selectionTarget = project.scoreTargets()[0]?.id;
    const selectionLayer = project.editableScoreLayers()[0]?.id;
    if (selectionTarget && selectionLayer) {
      const { document, revision } = project.patch(null, {});
      const clipboard = project.copyScoreSelection([selectionTarget]);
      const selection = { document, revision };
      project.applySelection({
        ...selection,
        op: { type: 'setSubjectiveDurationToObjective', targets: [selectionTarget] },
      });
      project.applySelection({
        ...selection,
        op: { type: 'replaceWithBuffer', targets: [selectionTarget], clipboard },
      });
      project.applySelection({
        ...selection,
        op: { type: 'convertToMachine', target: selectionTarget },
      });
      project.applySelection({
        ...selection,
        op: { type: 'pasteAsPolyObject', layer: selectionLayer, start: 1, clipboard },
      });
      project.applySelection({
        ...selection,
        op: {
          type: 'pasteBsbAsMachine',
          layer: selectionLayer,
          start: 1,
          clipboard: project.copyLibraryInstrument(project.instrumentTargets()[0]!.id),
        },
      });
      project.applySelection({
        ...selection,
        // @ts-expect-error Score clipboards are not instruments.
        op: { type: 'pasteBsbAsMachine', layer: selectionLayer, start: 1, clipboard },
      });
      project.applySelection({
        document,
        revision,
        op: {
          type: 'transform',
          targets: [selectionTarget],
          transform: { kind: 'shift', beats: 1 },
        },
      });
      project.applySelection({
        document,
        revision,
        op: { type: 'convertToPolyObject', targets: [selectionTarget], layer: selectionLayer },
      });
      const result = project.applySelection({
        document,
        revision,
        op: { type: 'paste', clipboard, layer: selectionLayer, start: 2 },
      });
      if (result?.type === 'added') {
        for (const target of result.targets) project.patch(target, {});
      }
      project.applySelection({
        document,
        revision,
        // @ts-expect-error history-only operations are not public
        op: { type: 'restore', targets: [selectionTarget] },
      });
      project.applySelection({
        document,
        revision,
        // @ts-expect-error a group movement requires a shared delta
        op: { type: 'move', moves: [{ target: selectionTarget, layer: selectionLayer }] },
      });
    }
    if (selectionTarget && selectionLayer) {
      const { document, revision } = project.patch(null, {});
      const patch = { document, revision };
      const xml = project.placedSoundObjectXml(selectionTarget);
      const created = project.applySelection({ ...patch, op: { type: 'addShared', xml } });
      if (created?.type === 'sharedDefinition') {
        const id: string = created.id;
        const itemXml = project.projectSoundObjectXml(id);
        const detachedXml: string = project.detachedProjectSoundObjectXml(id);
        project.applySelection({ ...patch, op: { type: 'replaceShared', id, xml: itemXml } });
        project.applySelection({
          ...patch,
          op: { type: 'insertShared', id, layer: selectionLayer, start: 0, linked: true },
        });
        project.applySelection({
          ...patch,
          op: { type: 'insertSoundObject', xml: detachedXml, layer: selectionLayer, start: 0 },
        });
        project.applySelection({ ...patch, op: { type: 'removeShared', id } });
      }
      for (const item of project.projectSoundObjects()) {
        const counts: number = item.linkedInstanceCount;
        void counts;
      }
      project.applySelection({
        ...patch,
        // @ts-expect-error insertion requires an explicit linked/independent choice
        op: { type: 'insertShared', id: 'library', layer: selectionLayer, start: 0 },
      });
    }
    for (const { id } of project.scoreObjectPropertiesTargets()) {
      const { document, revision } = project.patch(null, {});
      const patch = { document, revision, target: id };
      const { start } = project.scoreObjectProperties(id);
      const committed: boolean = project.applyScoreObjectProperties({
        ...patch,
        op: { type: 'setStart', ...start },
      });
      if (committed) throw new Error('Reapplying the same start changed the project');
      project.applyScoreObjectProperties({
        ...patch,
        // @ts-expect-error a timing edit requires an authored unit
        op: { type: 'setDuration', beats: 2 },
      });
      project.applyScoreObjectProperties({
        ...patch,
        // @ts-expect-error a retained timing sentinel cannot be selected by an edit
        op: { type: 'setTimeBehavior', behavior: 'NOT_SUPPORTED' },
      });
      project.applyScoreObjectProperties({
        ...patch,
        // @ts-expect-error property edits cannot replay history
        op: { type: 'restore' },
      });
    }
    for (const { id, kind } of project.scoreObjectPropertiesTargets()) {
      if (kind !== 'machine') continue;
      const { document, revision } = project.patch(null, {});
      const patch = { document, revision, target: id };
      const machine = project.machineSound(id);
      const gesture = { type: 'setValue' as const, widget: 'slider', value: 0.5 };
      project.applySoundObject({
        ...patch,
        op: { type: 'machine', edit: { type: 'bsb', edit: gesture, phase: 0.5 } },
      });
      project.applySoundObject({
        ...patch,
        // @ts-expect-error Machine phases are numeric.
        op: { type: 'machine', edit: { type: 'bsb', edit: gesture, phase: '0.5' } },
      });

      project.applySoundObject({
        ...patch,
        op: {
          type: 'machine',
          edit: { type: 'setInterfaceEditEnabled', enabled: machine.interfaceEditEnabled },
        },
      });
      project.applySoundObject({
        ...patch,
        // @ts-expect-error Match the XML graphic-interface flag with a boolean.
        op: { type: 'machine', edit: { type: 'setInterfaceEditEnabled', enabled: 'true' } },
      });
      const changed: boolean = project.applySoundObject({
        ...patch,
        op: {
          type: 'machine',
          edit: {
            type: 'setConfiguration',
            output: machine.output,
            scoreMode: machine.scoreMode,
            language: machine.language,
            editEnabled: machine.editEnabled,
          },
        },
      });
      if (changed) throw new Error('Reapplying the same Machine configuration changed the project');
      const opcode = machine.opcodes[0];
      if (opcode) {
        project.applySoundObject({
          ...patch,
          op: {
            type: 'machine',
            edit: { type: 'opcode', edit: { kind: 'edit', id: opcode.id, code: opcode.code } },
          },
        });
        project.applySoundObject({
          ...patch,
          // @ts-expect-error an opcode definition edit requires a named object
          op: { type: 'machine', edit: { type: 'opcode', edit: ['remove', opcode.id] } },
        });
      }
      const parameter = machine.parameters[0];
      if (parameter) {
        const editable: boolean = parameter.valueEditable;
        void editable;
        project.applySoundObject({
          ...patch,
          op: {
            type: 'machine',
            edit: {
              type: 'setAutomation',
              parameter: parameter.id,
              enabled: parameter.enabled,
              curve: parameter.curve,
              resolution: parameter.resolution,
              points: parameter.points,
            },
          },
        });
      }
      project.applySoundObject({
        ...patch,
        // @ts-expect-error internal inverses cannot cross the public edit boundary
        op: { type: 'machine', edit: { type: 'restore' } },
      });
    }
    for (const { id, kind } of project.scoreObjectPropertiesTargets()) {
      if (
        kind !== 'comment' &&
        kind !== 'audioFile' &&
        kind !== 'external' &&
        kind !== 'lineObject' &&
        kind !== 'zakLineObject' &&
        kind !== 'jMask' &&
        kind !== 'trackerObject' &&
        kind !== 'pythonObject' &&
        kind !== 'javaScriptObject' &&
        kind !== 'clojureObject'
      )
        continue;
      const { document, revision } = project.patch(null, {});
      const patch = { document, revision, target: id };
      const content = project.soundObjectContent(id);
      const changed: boolean = project.applySoundObject({
        ...patch,
        op: { type: 'setContent', content },
      });
      if (changed) throw new Error('Reapplying the same content changed the project');
      if (content.kind === 'lineObject' || content.kind === 'zakLineObject') {
        const line = content.lines[0]?.line;
        if (line) {
          const position: number | undefined = line.points[0]?.x;
          void position;
          // @ts-expect-error the decimal spelling must be retained as a string
          line.resolution = 0.1;
          // @ts-expect-error a point must name x and y
          line.points.push([0, 0.5]);
        }
      }
      if (content.kind === 'jMask') {
        const table: JMaskTable = {
          min: 0,
          max: 1,
          interpolationType: 1,
          interpolation: 0,
          points: [{ time: 0, value: 1 }],
        };
        const oscillator: JMaskGenerator = {
          kind: 'oscillator',
          oscillatorType: 0,
          phaseInit: 0.5,
          frequency: 1,
          freqTableEnabled: true,
          freqTable: table,
          exponent: 1,
        };
        const level: JMaskParameter = {
          name: 'Level',
          visible: true,
          generator: oscillator,
          mask: {
            high: 1,
            low: 0,
            mapValue: 2,
            highTableEnabled: true,
            lowTableEnabled: false,
            highTable: table,
            lowTable: table,
            enabled: true,
          },
          quantizer: {
            gridSize: 1,
            strength: 0.5,
            offset: 0,
            gridSizeTableEnabled: true,
            strengthTableEnabled: false,
            offsetTableEnabled: false,
            gridSizeTable: table,
            strengthTable: table,
            offsetTable: table,
            enabled: true,
          },
          accumulator: {
            highTable: table,
            lowTable: table,
            highTableEnabled: false,
            lowTableEnabled: false,
            mode: 3,
            low: 0,
            high: 1,
            initialValue: 0,
            enabled: true,
          },
        };
        const generators: JMaskGenerator[] = [
          { kind: 'constant', value: 1 },
          { kind: 'random', min: 1, max: 2 },
          { kind: 'segment', table },
          { kind: 'itemList', listType: 1, index: 0, direction: 0, listItems: [1, 2] },
          {
            kind: 'probability',
            settings: {
              selectedIndex: 4,
              generators: [
                { kind: 'uniform' },
                { kind: 'linear', direction: 0 },
                { kind: 'triangle' },
                {
                  kind: 'exponential',
                  direction: 2,
                  lambda: 0.5,
                  lambdaTableEnabled: true,
                  lambdaTable: table,
                },
                {
                  kind: 'gaussian',
                  sigma: 0.1,
                  mu: 0.5,
                  sigmaTableEnabled: false,
                  muTableEnabled: true,
                  sigmaTable: table,
                  muTable: table,
                },
                {
                  kind: 'cauchy',
                  alpha: 0.1,
                  mu: 0.5,
                  alphaTableEnabled: true,
                  muTableEnabled: false,
                  alphaTable: table,
                  muTable: table,
                },
                {
                  kind: 'beta',
                  a: 0.1,
                  b: 0.1,
                  aTableEnabled: false,
                  bTableEnabled: true,
                  aTable: table,
                  bTable: table,
                },
                {
                  kind: 'weibull',
                  s: 0.5,
                  t: 2,
                  sTableEnabled: true,
                  tTableEnabled: false,
                  sTable: table,
                  tTable: table,
                },
              ],
            },
          },
        ];
        const settings = {
          ...content.settings,
          parameters: [
            ...content.settings.parameters,
            level,
            ...generators.map((generator) => ({ name: generator.kind, generator, visible: true })),
          ],
        };
        project.applySoundObject({
          ...patch,
          op: { type: 'setContent', content: { kind: 'jMask', settings } },
        });
        // @ts-expect-error decimal seeds are represented as strings, not numbers
        content.settings.seed = 5;
        // @ts-expect-error oscillators require their full authored settings
        level.generator = { kind: 'oscillator' };
        // @ts-expect-error tables require named points rather than positional coordinates
        table.points.push([0.5, 0.75]);
        // @ts-expect-error accumulator state belongs to the detached generator run
        level.accumulator = { ...level.accumulator!, runningValue: 0 };
        // @ts-expect-error stateless distributions carry no extra settings
        const invalidSlot: JMaskDistribution = { kind: 'triangle', direction: 1 };
        void invalidSlot;
      }
      if (content.kind === 'trackerObject') {
        const track = content.grid.tracks[0];
        if (track) {
          const cells: string[] = track.notes[0].cells;
          void cells;
          // @ts-expect-error unsupported column kind
          track.columns[0].kind = 'file';
        }
      }
      if (content.kind === 'script') {
        const text: string = content.text;
        void text;
        // @ts-expect-error process-on-load is an authored Boolean
        content.onLoadProcessable = 'yes';
        // @ts-expect-error shell commands are a different object type
        content.language = 'shell';
      }
      if (content.kind === 'audioFile') {
        project.applySoundObject({
          ...patch,
          op: { type: 'replaceAudioFileSource', filePath: content.filePath, name: 'Take' },
        });
      }
      project.applySoundObject({
        ...patch,
        // @ts-expect-error external edits require the retained syntax
        op: { type: 'setContent', content: { kind: 'external', commandLine: '', scoreText: '' } },
      });
      project.applySoundObject({
        ...patch,
        // @ts-expect-error positional payloads are not authorable
        op: { type: 'setContent', content: ['comment', 'text'] },
      });
    }
    {
      const target = { kind: 'score' } as const;
      const count: number = project.noteProcessorCount(target);
      const processors = project.noteProcessorChain(target);
      if (count !== processors.length) throw new Error('Count differs from chain');
      const { document, revision } = project.patch(null, {});
      const changed: boolean = project.applyNoteProcessors({
        document,
        revision,
        target,
        op: { type: 'replace', processors },
      });
      if (changed) throw new Error('Reapplying the same processors changed the project');
      project.applyNoteProcessors({
        document,
        revision,
        target,
        op: {
          type: 'savePreset',
          name: 'Motion',
          processors: [
            {
              kind: 'randomAdd',
              field: 4,
              min: 0,
              max: 1,
              seedUsed: true,
              seed: '-9223372036854775808',
            },
            { kind: 'randomMultiply', field: 4, min: 0, max: 1, seedUsed: false, seed: '0' },
            { kind: 'lineAdd', field: 4, line: '0 1' },
            { kind: 'lineMultiply', field: 4, line: '0 2' },
            { kind: 'timeWarp', line: '0 120' },
            // @ts-expect-error signed 64-bit seeds use decimal strings
            { kind: 'randomMultiply', field: 4, min: 0, max: 1, seedUsed: true, seed: 1 },
          ],
        },
      });
      project.applyNoteProcessors({
        document,
        revision,
        target,
        op: { type: 'replace', processors, savePreset: 'Template' },
      });
      project.applyNoteProcessors({
        document,
        revision,
        target,
        // @ts-expect-error Equals retains a complete numeric token as text
        op: { type: 'replace', processors: [{ kind: 'equals', field: 4, value: 2 }] },
      });
    }
    for (const { kind, layers } of project.keyedScoreTimeline()) {
      if (kind !== 'patterns') continue;
      for (const {
        key: row,
        objects: [source],
      } of layers) {
        if (source?.kind === 'blue.soundObject.PianoRoll') {
          const target = source.key;
          const { document, revision } = project.patch(null, {});
          const { snapEnabled, snapValue } = project.patternSourcePianoRoll(row, target);
          const op = { type: 'setSnap', enabled: snapEnabled, value: snapValue } as const;
          const edit: PatternSourcePianoRollPatch = { document, revision, row, target, op };
          const changed: boolean = project.applyPatternSourcePianoRoll(edit);
          void changed;
          // @ts-expect-error Placed edits reject a Pattern source address
          project.applyPianoRoll(edit);
          // @ts-expect-error Embedded rolls require their owning row
          project.applyPatternSourcePianoRoll({ document, revision, target, op });
        }
        if (source?.kind !== 'blue.soundObject.PatternObject') continue;
        const target = source.key;
        const { document, revision } = project.patch(null, {});
        const { beats } = project.patternSourceGrid(row, target);
        const op = { type: 'setBeats', beats } as const;
        const sourcePatch: PatternSourceGridPatch = { document, revision, row, target, op };
        project.applyPatternSourceGrid(sourcePatch);
        // @ts-expect-error Embedded sources cannot be addressed as placements
        project.applyPatternGrid(sourcePatch);
        // @ts-expect-error A placed helper must not erase the source address
        const misplaced: PatternGridPatch = sourcePatch;
        void misplaced;
        // @ts-expect-error A placed-only address cannot authorize a row-source edit
        project.applyPatternSourceGrid({ document, revision, target, op });
        project.applyPatternSourceGrid({
          document,
          revision,
          row,
          target,
          // @ts-expect-error Replay operations are private
          op: { type: 'restore' },
        });
      }
    }
    for (const { id } of project.patternGridTargets()) {
      const { document, revision } = project.patch(null, {});
      const patch = { document, revision, target: id };
      const { rows } = project.patternGrid(id);
      const row = rows[0];
      if (!row) continue;
      const committed: boolean = project.applyPatternGrid({
        ...patch,
        op: { type: 'setRowMute', row: 0, muted: row.muted },
      });
      if (committed) throw new Error('Reapplying the same mute changed the project');
      project.applyPatternGrid({
        ...patch,
        op: { type: 'setSteps', cells: [{ row: 0, step: 0 }], enabled: row.steps[0] === '1' },
      });
      project.applyPatternGrid({ ...patch, op: { type: 'setRowName', row: 0, name: row.name } });
      project.applyPatternGrid({ ...patch, op: { type: 'setRowScore', row: 0, score: row.score } });
      project.applyPatternGrid({ ...patch, op: { type: 'addRow' } });
      project.applyPatternGrid({ ...patch, op: { type: 'removeRow', row: 0 } });
      project.applyPatternGrid({ ...patch, op: { type: 'moveRow', row: 0, to: 1 } });
      project.applyPatternGrid({ ...patch, op: { type: 'setBeats', beats: 4 } });
      project.applyPatternGrid({ ...patch, op: { type: 'setSubdivisions', subdivisions: 4 } });
      project.applyPatternGrid({
        ...patch,
        // @ts-expect-error addRow creates a default row at the end
        op: { type: 'addRow', row: 0 },
      });
      project.applyPatternGrid({
        ...patch,
        // @ts-expect-error name and score are distinct operations
        op: { type: 'setRowName', row: 0, score: row.score },
      });
      project.applyPatternGrid({
        ...patch,
        // @ts-expect-error use named row and step fields
        op: { type: 'setSteps', cells: [[0, 0]], enabled: true },
      });
      project.applyPatternGrid({
        ...patch,
        // @ts-expect-error grid edits cannot replay history
        op: { type: 'restore' },
      });
    }
    for (const { id: target } of project.pianoRollTargets()) {
      const { document, revision } = project.patch(null, {});
      const {
        notes,
        snapEnabled,
        snapValue,
        useGlobalRuler,
        primaryTimeDisplay,
        secondaryRulerEnabled,
        secondaryTimeDisplay,
        scaleName,
        instrumentId,
        template,
        baseFrequency,
        pchGenerationMethod,
        transposition,
      } = project.pianoRoll(target);
      const timingPatch = { document, revision, target };
      const snap = { type: 'setSnap', enabled: snapEnabled, value: snapValue } as const;
      const zoom = { type: 'zoom', direction: 'verticalOut' } as const;
      const applyZoom = (): boolean => project.applyPianoRoll({ ...timingPatch, op: zoom });
      void applyZoom;
      project.applyPianoRoll({
        ...timingPatch,
        // @ts-expect-error zoom commands take one named direction
        op: { type: 'zoom', direction: 'up' },
      });
      const ruler = {
        type: 'setRuler',
        useGlobalRuler,
        primaryTimeDisplay,
        secondaryRulerEnabled,
        secondaryTimeDisplay,
      } as const;
      if (project.applyPianoRoll({ ...timingPatch, op: snap }))
        throw new Error('Reapplying the same snap changed the roll');
      if (project.applyPianoRoll({ ...timingPatch, op: ruler }))
        throw new Error('Reapplying the same ruler changed the roll');
      project.applyPianoRoll({
        ...timingPatch,
        // @ts-expect-error snap editing requires both the toggle and the step
        op: { type: 'setSnap', value: snapValue },
      });
      project.applyPianoRoll({
        ...timingPatch,
        // @ts-expect-error ruler formats use the serialized enum literals
        op: { ...ruler, secondaryTimeDisplay: 'samples' },
      });
      project.applyPianoRoll({
        ...timingPatch,
        // @ts-expect-error changing inheritance also supplies the retained local settings
        op: { type: 'setRuler', useGlobalRuler: true },
      });
      const settings = {
        type: 'setProperties',
        instrumentId,
        template,
        baseFrequency,
        pchGenerationMethod,
        transposition,
      } as const;
      const unchanged: boolean = project.applyPianoRoll({
        document,
        revision,
        target,
        op: settings,
      });
      if (unchanged) throw new Error('Reapplying settings for ' + scaleName + ' changed the roll');
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error settings require a complete set of values
        op: { type: 'setProperties', instrumentId },
      });
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error the numbered methods are 0, 1 and 2
        op: { ...settings, pchGenerationMethod: 3 },
      });
      const fieldPatch = { document, revision, target };
      const field: PianoFieldDefinition = {
        fieldName: 'depth',
        fieldType: 'CONTINUOUS',
        minValue: 0,
        maxValue: 1,
        defaultValue: 0.5,
      };
      project.applyPianoRoll({ ...fieldPatch, op: { type: 'addField', definition: field } });
      const [definition] = project.pianoRoll(target).fieldDefinitions;
      if (definition) {
        const changedField: boolean = project.applyPianoRoll({
          ...fieldPatch,
          op: { type: 'updateField', index: 0, definition },
        });
        if (changedField) throw new Error('Reapplying a definition changed the project');
      }
      project.applyPianoRoll({ ...fieldPatch, op: { type: 'moveField', index: 0, to: 1 } });
      project.applyPianoRoll({ ...fieldPatch, op: { type: 'removeField', index: 0 } });
      project.applyPianoRoll({
        ...fieldPatch,
        // @ts-expect-error update uses a complete named definition
        op: { type: 'updateField', index: 0, definition: { defaultValue: 0.5 } },
      });
      project.applyPianoRoll({
        ...fieldPatch,
        // @ts-expect-error field types use the serialized enum literals
        op: { type: 'addField', definition: { ...field, fieldType: 'Discrete' } },
      });
      project.applyPianoRoll({
        ...fieldPatch,
        // @ts-expect-error field positions are numeric indices
        op: { type: 'moveField', index: 0, to: '1' },
      });
      project.applyPianoRoll({
        ...fieldPatch,
        // @ts-expect-error field edits cannot replay history
        op: { type: 'restoreFields' },
      });
      const scalePatch = { document, revision, target };
      project.applyPianoRoll({
        ...scalePatch,
        op: { type: 'importScale', text: 'Narrow tuning\n2\n3/2\n3' },
      });
      project.applyPianoRoll({ ...scalePatch, op: { type: 'resetScale' } });
      project.applyPianoRoll({
        ...scalePatch,
        // @ts-expect-error Scala imports require source text
        op: { type: 'importScale' },
      });
      project.applyPianoRoll({
        ...scalePatch,
        // @ts-expect-error Scala import takes text
        op: { type: 'importScale', text: ['Narrow tuning', '2', '3/2', '3'] },
      });
      project.applyPianoRoll({
        ...scalePatch,
        // @ts-expect-error reset uses the canonical default
        op: { type: 'resetScale', text: 'Narrow tuning' },
      });
      project.applyPianoRoll({
        ...scalePatch,
        // @ts-expect-error scale edits cannot replay history
        op: { type: 'restoreScale' },
      });
      const note = notes[0];
      if (!note) continue;
      const detail: PianoNoteDetails = project.pianoRoll(target).noteDetails[0];
      const value: PianoFieldValue = { index: 0, value: detail.fieldValues[0] };
      if (definition) {
        project.applyPianoRoll({
          ...fieldPatch,
          op: { type: 'setFieldValues', field: 0, values: [value] },
        });
      }
      project.applyPianoRoll({
        ...fieldPatch,
        op: { type: 'setNoteTemplate', index: 0, template: detail.noteTemplate ?? '' },
      });
      project.applyPianoRoll({
        ...fieldPatch,
        // @ts-expect-error clear a template with an empty string
        op: { type: 'setNoteTemplate', index: 0, template: null },
      });
      project.applyPianoRoll({
        ...fieldPatch,
        // @ts-expect-error values require named note indices and numbers
        op: { type: 'setFieldValues', field: 0, values: [[0, 1]] },
      });
      project.applyPianoRoll({
        ...fieldPatch,
        // @ts-expect-error field values address a zero-based definition index
        op: { type: 'setFieldValues', field: 'depth', values: [value] },
      });
      project.applyPianoRoll({
        ...fieldPatch,
        // @ts-expect-error note value edits cannot replay history
        op: { type: 'restoreNoteDetails' },
      });
      const { start, octave, scaleDegree } = note;
      const changed: boolean = project.applyPianoRoll({
        document,
        revision,
        target,
        op: { type: 'moveNote', index: 0, start, octave, scaleDegree },
      });
      if (changed) throw new Error('Reapplying the same note coordinates changed the project');
      const resized: boolean = project.applyPianoRoll({
        document,
        revision,
        target,
        op: { type: 'resizeNote', index: 0, start, duration: note.duration },
      });
      if (resized) throw new Error('Reapplying the same note span changed the project');
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error moveNote takes individual named coordinates
        op: { type: 'moveNote', index: 0, coordinates: [start, octave, scaleDegree] },
      });
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error resizeNote requires a duration
        op: { type: 'resizeNote', index: 0, start },
      });
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error resizeNote does not accept pitch fields
        op: { type: 'resizeNote', index: 0, start, duration: note.duration, octave },
      });
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error history restore variants are private
        op: { type: 'restoreSpan', index: 0, start, duration: note.duration },
      });
      const add = {
        type: 'addNote',
        start: 0,
        duration: note.duration,
        octave,
        scaleDegree,
      } as const;
      const added: boolean = project.applyPianoRoll({ document, revision, target, op: add });
      if (!added) throw new Error('Appending a note must change the project');
      const removed: boolean = project.applyPianoRoll({
        document,
        revision: project.revision(),
        target,
        op: { type: 'removeNote', index: notes.length },
      });
      if (!removed) throw new Error('Removing the appended note must change the project');
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error addNote appends and has no index
        op: { ...add, index: 0 },
      });
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error addNote requires named start, duration and pitch fields
        op: { type: 'addNote', start, duration: note.duration, octave },
      });
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error removeNote requires the authored index
        op: { type: 'removeNote' },
      });
      project.applyPianoRoll({
        document,
        revision,
        target,
        // @ts-expect-error removeNote accepts an index only
        op: { type: 'removeNote', index: 0, start },
      });
      const current = { document, revision: project.revision(), target };
      const movedGroup: boolean = project.applyPianoRoll({
        ...current,
        op: { type: 'moveNotes', notes: [{ index: 0, start, octave, scaleDegree }] },
      });
      const resizedGroup: boolean = project.applyPianoRoll({
        ...current,
        op: { type: 'resizeNotes', notes: [{ index: 0, start, duration: note.duration }] },
      });
      if (movedGroup || resizedGroup) throw new Error('Reapplying the same note group changed it');
      const removedGroup: boolean = project.applyPianoRoll({
        ...current,
        op: { type: 'removeNotes', indices: [0] },
      });
      if (!removedGroup) throw new Error('Removing a note group must change the project');
      project.applyPianoRoll({
        ...current,
        // @ts-expect-error group moves take named records
        op: { type: 'moveNotes', notes: [[0, start, octave, scaleDegree]] },
      });
      project.applyPianoRoll({
        ...current,
        // @ts-expect-error group resize records require duration
        op: { type: 'resizeNotes', notes: [{ index: 0, start }] },
      });
      project.applyPianoRoll({
        ...current,
        // @ts-expect-error group removal takes an array of indices
        op: { type: 'removeNotes', indices: 0 },
      });
      const pasteNote: PianoNotePaste = {
        ...note,
        start: 0,
        fieldValues: [],
        noteTemplate: null,
      };
      const pasted: boolean = project.applyPianoRoll({
        document,
        revision: project.revision(),
        target,
        op: { type: 'pasteNotes', notes: [pasteNote] },
      });
      if (!pasted) throw new Error('Pasting a note must change the project');
      project.applyPianoRoll({
        ...current,
        op: {
          type: 'pasteNotes',
          // @ts-expect-error paste requires field values and a nullable template
          notes: [{ start, duration: note.duration, octave, scaleDegree }],
        },
      });
    }
    const { document, revision, snapValue } = project.markerState();
    project.applyMarker({
      document,
      revision,
      op: { type: 'setTime', sourceIndex: 0, beat: 4, timeBase: 'BBF' },
    });
    const changed: boolean = project.applyMarker({
      document,
      revision,
      op: { type: 'setSnapValue', value: snapValue },
    });
    if (changed) throw new Error('Reapplying the same snap value changed the project');
    // @ts-expect-error moving a marker needs its authored index and new beat
    project.applyMarker({ document, revision, op: { type: 'move', sourceIndex: 0 } });
    // @ts-expect-error snap values must come from the named catalog
    project.applyMarker({ document, revision, op: { type: 'setSnapValue', value: 'custom' } });
    const csd: string = await project.compile({
      openSession: async () => host,
      audioLayout: { 'late.wav': 1 },
    });
    // @ts-expect-error audio layout values are numeric channel counts
    await project.compile({ openSession: () => host, audioLayout: { 'late.wav': '1' } });
    const metered: StandaloneCsdResult = await project.compileWithBindings({
      openSession: () => host,
      emitMetering: true,
    });
    const meters: MeterBindingMap | undefined = metered.meterBindingMap;
    const strip = meters?.entries[0];
    if (strip && strip.kind !== 'master') {
      const index: number = strip.channelIndex;
      if (index < 0) throw new Error('Invalid meter strip index');
    }
    // @ts-expect-error the meter option is boolean
    await project.compileWithBindings({ emitMetering: 'true' });
    // @ts-expect-error compile always returns an unmetered CSD string
    await project.compile({ emitMetering: true });
    // @ts-expect-error title must be text
    project.edit({ title: 12 });
    // @ts-expect-error every session must support disposal
    await project.compile({ openSession: () => ({ resolve: host.resolve }) });
    return csd;
  } finally {
    project.close();
  }
}

export function checkClipTimeline(project: BlueProject): [string, number, number | null] {
  const { key, slot, durationBeats } = project.keyedScoreTimeline()[0].layers[0].clips[0];
  // @ts-expect-error The legacy timeline keeps only the clip count.
  void project.scoreTimeline()[0].layers[0].clips;
  return [key, slot, durationBeats];
}

export function checkAudioRepair(project: BlueProject) {
  const { document, revision } = project.patch(null, {});
  const [originalPath] = project.repairableAudioPaths();
  const replacement = { originalPath, replacementPath: 'media/take.wav', durationSeconds: 2 };
  const changed: boolean = project.applyAudioRepair({
    document,
    revision,
    replacements: [{ ...replacement, channels: 2 }],
  });
  // @ts-expect-error Only mono and stereo sources can be supplied.
  project.applyAudioRepair({ document, revision, replacements: [{ ...replacement, channels: 3 }] });
  // @ts-expect-error A repair always needs the observed revision.
  project.applyAudioRepair({ document, replacements: [] });
  return changed;
}

export function checkClipRelink(project: BlueProject) {
  const { document, revision } = project.patch(null, {});
  const target = project.keyedScoreTimeline()[0].layers[0].clips[0].key;
  const patch = { document, revision, target };
  const changed: boolean = project.applyAudioClip({
    ...patch,
    op: { type: 'relink', path: 'take.wav', channels: 2, durationSeconds: 4 },
  });
  project.applyAudioClip({
    ...patch,
    // @ts-expect-error Track relinking requires a verified mono or stereo channel count.
    op: { type: 'relink', path: 'take.wav', channels: 3, durationSeconds: 4 },
  });
  return changed;
}

export function checkClipEditing(project: BlueProject) {
  const layer = project.keyedScoreTimeline()[0].layers[0];
  const { document, revision } = project.patch(null, {});
  const clip = { document, revision, target: layer.clips[0].key };
  project.applyAudioClip({
    document,
    revision,
    target: layer.key,
    op: {
      type: 'create',
      name: 'Take',
      path: 'take.wav',
      channels: 2,
      durationSeconds: 3,
      startBeat: 0,
    },
  });
  const targets = [clip.target];
  project.applySelection({
    document,
    revision,
    op: { type: 'replaceTrackAudio', targets, xml: '<audioClip/>' },
  });
  project.applySelection({
    document,
    revision,
    // @ts-expect-error Track audio replacement takes detached XML.
    op: { type: 'replaceTrackAudio', targets, clipboard: project.copyScoreSelection(targets) },
  });
  project.applyAudioClip({ ...clip, op: { type: 'move', startBeat: 2 } });
  project.applyAudioClip({ ...clip, op: { type: 'moveToTrack', layer: layer.key, startBeat: 3 } });
  project.applyAudioClip({
    ...clip,
    op: { type: 'setSourceRange', startSeconds: 0.25, endSeconds: 1 },
  });
  project.applyAudioClip({ ...clip, op: { type: 'setSourceRange', startSeconds: 0.25 } });
  project.applyAudioClip({ ...clip, op: { type: 'setBpm', bpm: 108 } });
  project.applyAudioClip({ ...clip, op: { type: 'setDuration', seconds: 0.75 } });
  // @ts-expect-error Move destination requires a layer key.
  project.applyAudioClip({ ...clip, op: { type: 'moveToTrack', startBeat: 3 } });
  // @ts-expect-error Source bounds use seconds.
  project.applyAudioClip({ ...clip, op: { type: 'setSourceRange', startBeat: 0 } });
  // @ts-expect-error Exact duration is not a beat count.
  project.applyAudioClip({ ...clip, op: { type: 'setDuration', beats: 1 } });
  // @ts-expect-error BPM is numeric.
  project.applyAudioClip({ ...clip, op: { type: 'setBpm', bpm: '120' } });
  project.applyAudioClip({ ...clip, op: { type: 'trimLeft', startBeat: 1 } });
  project.applyAudioClip({ ...clip, op: { type: 'trimRight', endBeat: 2 } });
  project.applyAudioClip({ ...clip, op: { type: 'fadeIn', seconds: 0.1 } });
  project.applyAudioClip({ ...clip, op: { type: 'fadeOut', seconds: 0.3 } });
  project.applyAudioClip({ ...clip, op: { type: 'fitToBeats', beats: 4 } });
  project.applyAudioClip({ ...clip, op: { type: 'setSpeedMode', mode: 'repitch' } });
  project.applyAudioClip({ ...clip, op: { type: 'paste', xml: '<audioClip/>', startBeat: 2 } });
  // @ts-expect-error Pasting needs a start beat.
  project.applyAudioClip({ ...clip, op: { type: 'paste', xml: '<audioClip/>' } });
  // @ts-expect-error Only supported playback modes may cross the document boundary.
  project.applyAudioClip({ ...clip, op: { type: 'setSpeedMode', mode: 'tape' } });
  // @ts-expect-error Fitting requires a beat count.
  project.applyAudioClip({ ...clip, op: { type: 'fitToBeats', seconds: 2 } });
  // @ts-expect-error Fade duration is in seconds.
  project.applyAudioClip({ ...clip, op: { type: 'fadeOut', endBeat: 3 } });
}

export function checkScheduledScore(project: BlueProject) {
  const prepared: ScheduledScore = project.prepareScheduledScore();
  const first = prepared.events[0];
  const parameter: string | undefined = prepared.startup.parameters[0]?.compilationVarName;
  const gate: number | undefined = prepared.startup.mixerGateBindings?.gates[0]?.initial;
  const panner: string | undefined = prepared.startup.pannerBindings?.channels[0]?.modeChannel;
  return {
    key: BigInt(first.key),
    beat: first.startBeat,
    startup: prepared.startup.csdText,
    parameter,
    gate,
    panner,
  };
}

export function checkOpcodeExchange(
  bindings: OpcodeTransferBindings,
  project: BlueProject,
  xml: string,
  source: string,
) {
  const parsed: OpcodeDefinition = parseOpcodeXml(bindings, xml);
  const declarations: OpcodeDefinition[] = parseCsoundOpcodes(bindings, source);
  const encoded: string = writeOpcodeXml(bindings, parsed);
  const formatted: string = formatOpcodeDefinitionSource(bindings, parsed);
  const { document, revision, opcodes } = project.projectOpcodeState();
  const inserted: boolean = project.applyProjectOpcodeDefinition({
    document,
    revision,
    edit: { kind: 'insert', after: opcodes[0].id, definitions: [...declarations, parsed] },
  });
  // @ts-expect-error An exchange payload has no runtime ID
  writeOpcodeXml(bindings, opcodes[0]);
  // @ts-expect-error A definition must include authored comments, even when empty
  const invalid: OpcodeDefinition = {
    name: 'Tone',
    style: 'CLASSIC',
    outTypes: '0',
    inputs: '0',
    code: '',
  };
  void invalid;
  return { encoded, formatted, inserted };
}

export function checkPreparedTrackScore(project: BlueProject) {
  const prepared = project.prepareTrackScore(({ path }) => ({
    kind: 'audio',
    path: '/verified/' + path,
    channels: 2,
    sampleRate: 48000,
    frames: 48000,
  }));
  return {
    key: BigInt(prepared.events[0].key),
    trackKey: prepared.events[0].trackKey,
    renderedEnd: prepared.events[0].renderedEnd,
    mediaId: prepared.events[0].mediaId,
    frames: prepared.events[0].stretch?.outputFrames,
    single: prepared.event?.key,
    mixerSeed: prepared.startup.mixerGateBindings?.gates[0]?.initial,
  };
}
