// Synthetic script labels are opaque. Only the injected TypeScript mock interprets them.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { expected, scripted } from './host-reference.mjs';

function fixture(language, onLoad) {
  const python = language === 'python';
  const type = python ? 'blue.soundObject.PythonObject' : 'blue.clojure.soundObject.ClojureObject';
  const field = language + 'Code';
  const processor = python
    ? `<noteProcessorChain>
    <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>transpose</code></noteProcessor>
    <noteProcessor type="blue.noteProcessor.AddProcessor"><pfield>3</pfield><value>1</value></noteProcessor>
    <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>verify</code></noteProcessor>
  </noteProcessorChain>`
    : '';
  const machine = `<soundObject type="blue.soundObject.Machine">
    <subjectiveDuration type="BEATS"><csoundBeats>3</csoundBeats></subjectiveDuration>
    <outputMode>SCORE</outputMode>
    <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name></instrument>
    <scoreGeneration mode="SCRIPT" languageType="${language.toUpperCase()}">
      <code>machine</code><noteText/><commandLine>${python ? '' : 'argument'}</commandLine>
    </scoreGeneration><comment/>
  </soundObject>`;
  return scripted
    .replace('JavaScriptInstrument', 'PythonInstrument')
    .replace(/<instrumentText>[\s\S]*?<\/instrumentText>/, '<instrumentText>sine</instrumentText>')
    .replace('blue.soundObject.JavaScriptObject', type)
    .replace('onLoadProcessable="true"', `onLoadProcessable="${onLoad}"`)
    .replace(
      /<javaScriptCode>[\s\S]*?<\/javaScriptCode>/,
      `<timeBehavior>2</timeBehavior><${field}>phrase</${field}>${processor}`,
    )
    .replace('</soundLayer>', machine + '</soundLayer>');
}

async function referenceCase(language, onLoad, disk) {
  const xml = fixture(language, onLoad);
  const requests = [];
  const replies = [];
  function script(language, phase, { code, blueDuration, commandline }, text) {
    requests.push({
      kind: 'script',
      language,
      phase,
      code,
      duration: blueDuration ?? 0,
      command: commandline ?? null,
    });
    replies.push({ kind: 'text', text });
    return {
      ok: true,
      result: phase === 'instrument' ? { instrumentText: text } : { scoreText: text },
    };
  }
  function score(request) {
    return script(
      language,
      'score',
      request,
      request.code === 'machine' ? 'i1 1 1 330' : 'i1 0 1 220',
    );
  }
  const runtime = {
    evaluateJythonScoreObject(request) {
      return onLoad && !requests.length
        ? script('python', 'onLoad', request, 'ignored')
        : score(request);
    },
    evaluateClojure(request) {
      // Clojure eval receives only code. The portable host also carries placement duration.
      assert.deepEqual(request, { code: 'phrase' });
      script('clojure', 'onLoad', { ...request, blueDuration: 2 }, 'ignored');
      return { ok: true, result: {} };
    },
    evaluateJythonObjectBuilder: score,
    evaluateClojureScoreObject: score,
    evaluateJythonInstrument(request) {
      return script('python', 'instrument', request, 'outs 0, 0');
    },
    processJythonNoteList({ code, notes }) {
      requests.push({ kind: 'pythonProcessor', code, notes });
      if (code === 'verify') {
        assert.deepEqual(notes[0].pfields, ['1', '0', '-1', '440']);
        assert.equal(notes[0].subjectiveDuration, 1);
        assert.equal(notes[0].tied, true);
        replies.push({ kind: 'notes', notes });
        return { ok: true, result: { notes } };
      }
      assert.deepEqual(notes[0].pfields, ['1', '0', '1', '220']);
      const result = {
        notes: notes.map((note) => ({
          ...note,
          pfields: [...note.pfields.slice(0, 2), '-2', '440'],
          subjectiveDuration: 2,
          tied: true,
        })),
      };
      replies.push({ kind: 'notes', ...result });
      return { ok: true, result };
    },
  };
  const csd = await expected(xml, disk, runtime);
  assert.deepEqual(
    requests.map((r) => r.code),
    [
      ...(onLoad ? ['phrase'] : []),
      'phrase',
      ...(language === 'python' ? ['transpose', 'verify'] : []),
      'machine',
      'sine',
    ],
  );
  return { xml, requests, replies, csd };
}

export async function javaCases() {
  const cases = [];
  for (const language of ['python', 'clojure']) {
    for (const onLoad of [true, false]) {
      for (const disk of [false, true]) {
        cases.push({ ...(await referenceCase(language, onLoad, disk)), disk });
      }
    }
  }
  return cases;
}

export function replayNative(cases) {
  const exe = fileURLToPath(
    new URL(
      '../target/debug/examples/java_replay' + (process.platform === 'win32' ? '.exe' : ''),
      import.meta.url,
    ),
  );
  const result = spawnSync(exe, [], {
    input: JSON.stringify(cases),
    encoding: 'utf8',
    timeout: 30000,
  });
  if (result.error) throw result.error;
  assert.equal(result.status, 0, result.stderr);
}
