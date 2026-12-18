// The Node and browser hosts time the same public calls. Keep fixture
// generation, validation and memory sampling outside the timed regions.
import { BlueProject } from './index.mjs';

function checked(report) {
  if (!report.ok || report.diagnostics.length) throw new Error(JSON.stringify(report));
}

function fixtures(sine) {
  function sequence(events) {
    const beats = events / 8;
    const notes = Array.from(
      { length: events },
      (_, i) => 'i1 ' + i / 8 + ' 0.125 ' + (440 + i) + ' 0.2',
    );
    return sine
      .replace('<csoundBeats>2</csoundBeats>', '<csoundBeats>' + beats + '</csoundBeats>')
      .replace(
        '<csoundBeats>4</csoundBeats>',
        '<csoundBeats>' + Math.ceil(beats / 4) * 4 + '</csoundBeats>',
      )
      .replace('i1 0 2 440 0.2', notes.join('\n'));
  }
  return [
    { name: 'sine', xml: sine, events: 1 },
    { name: 'sequence', xml: sequence(500), events: 500 },
    { name: 'dense', xml: sequence(8000), events: 8000 },
  ];
}

export async function measure(bindings, { sine, warmups, runs, copies, cycles }, hostMemory) {
  const bytes = (text) => new TextEncoder().encode(text).length;
  const results = [];
  let prefix = 0;
  for (const { name, xml, events } of fixtures(sine)) {
    const peak = {};
    function sample() {
      const current = { ...hostMemory(), wasmLinear: bindings.linearMemoryBytes() };
      if (!(current.wasmLinear > 0)) throw new Error('WASM memory unavailable');
      for (const [key, value] of Object.entries(current))
        peak[key] = Math.max(peak[key] ?? 0, value);
      return current;
    }
    const before = sample();
    const trials = [];
    for (let i = 0; i < warmups + runs; i++) {
      const doc = new BlueProject(bindings);
      const ms = {};
      let saved;
      let csd;
      try {
        const id = 'bench-' + prefix++;
        let start = performance.now();
        const report = doc.load(xml, name, id);
        ms.load = performance.now() - start;
        checked(report);
        sample();

        start = performance.now();
        saved = doc.saveXml();
        ms.save = performance.now() - start;
        sample();

        start = performance.now();
        csd = await doc.compile();
        ms.compile = performance.now() - start;
        sample();
        if (!csd.includes('<CsoundSynthesizer>') || csd.match(/^i1\t/gm)?.length !== events)
          throw new Error('Incorrect score for ' + name);
        if (doc.saveXml() !== saved) throw new Error('Compilation changed the project');

        // Batch the small echo to reduce quantization on browser clocks.
        let echo;
        start = performance.now();
        for (let j = 0; j < copies; j++) echo = bindings.copyText(saved);
        ms.copyBatch = performance.now() - start;
        if (echo !== saved) throw new Error('WASM echo changed the XML');
        sample();
      } finally {
        doc.close();
      }

      const reload = new BlueProject(bindings);
      try {
        checked(reload.load(saved, name, 'reload-' + prefix++));
        if (reload.saveXml() !== saved || (await reload.compile()) !== csd)
          throw new Error('Unstable reload');
      } finally {
        reload.close();
      }

      const ids = Array.from({ length: cycles }, () => 'cycle-' + prefix++);
      const reports = Array.from({ length: cycles });
      const start = performance.now();
      for (let j = 0; j < cycles; j++) {
        const next = new BlueProject(bindings);
        try {
          reports[j] = next.load(xml, name, ids[j]);
        } finally {
          next.close();
        }
      }
      ms.openLoadCloseBatch = performance.now() - start;
      const afterCycles = sample();
      reports.forEach(checked);
      trials.push({
        warmup: i < warmups,
        ms,
        savedBytes: bytes(saved),
        csdBytes: bytes(csd),
        afterCycles,
      });
    }
    results.push({
      name,
      events,
      inputBytes: bytes(xml),
      trials,
      memoryBytes: { before, peak, after: sample() },
    });
  }
  return results;
}
