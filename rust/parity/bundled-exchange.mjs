// Only these reviewed bytes may enter this live comparison. No project commands
// or scripts are executed. Keep approval independent of generation-manifest.json.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

const examples = [
  ['features/mixer', '23c69812998a56980badba939078ad1cd9c234f5372ff8b0608fea6fef63fd9e', 1, 0],
  [
    'features/blueLiveMidi',
    'cddcbf3ef832c5705f98f02a425908a2650929780bde4a39cb5d7a2d8c2f405d',
    0,
    1,
  ],
  ['soundObjects/lineObject2', '9b99964e292befb3d70dffd6f98602ed3775f73e0be60d2347ac9ae33b3487f6'],
  ['soundObjects/pianoRoll', 'd80f15a9a1587513a6bbc6b9963415528f60f8beebacb5e81e359e6a362e8975'],
];

export function reviewedExamples(read = readFileSync) {
  return examples.map(([file, sha256, layer, index]) => {
    const path = 'packages/blue-app/assets/examples/' + file + '.blue';
    const bytes = read(new URL('../../' + path, import.meta.url));
    assert.equal(
      createHash('sha256').update(bytes).digest('hex'),
      sha256,
      path + ' changed. Review for executable content before updating the digest.',
    );
    return { path, xml: bytes.toString('utf8'), layer, index };
  });
}

export function prepareExchange({ path, xml, layer, index }, readProjectXml, compilePair) {
  const original = readProjectXml(xml, { kind: 'project', label: path });
  assert.ok(original.ok, path + ' ' + JSON.stringify(original.diagnostics));
  const source = original.value;
  if (layer === undefined) return instrumentExchange(source, path, compilePair);
  const first = (project) => project.getScore()[0][0][0];
  const second = (project) => project.getScore()[0][layer][index];
  const canonical = source.saveToString();
  const initial = compilePair(source, () => source.saveToString());
  const event = first(source).getScoreText();
  const sibling = second(source).getScoreText();
  const level = sibling.replace(/\b80\b/, '76');
  const scoreText = event.replace(/^(i-?\d+) 0 /, '$1 0.125 ');
  assert.notEqual(level, sibling, path);
  assert.notEqual(scoreText, event, path);
  second(source).setScoreText(level);
  const before = source.saveToString();
  return {
    before,
    change: { title: source.getProjectProperties().title, scoreText },
    verifyExchange(returned, result, label) {
      assert.equal(result.before, before, label + ' TypeScript handoff');
      assert.equal(first(returned).getScoreText(), scoreText, label);
      assert.equal(second(returned).getScoreText(), level, label);
      const regenerated = compilePair(returned, () => returned.saveToString());
      for (const method of ['toCSD', 'toDiskCSD']) {
        const afterTypeScript = result.csd[0][method];
        assert.notEqual(afterTypeScript, initial[method], label + ' TypeScript edit ' + method);
        assert.notEqual(regenerated[method], afterTypeScript, label + ' Rust edit ' + method);
        assert.equal(regenerated[method], result.csd.at(-1)[method], label + ' return ' + method);
      }
      first(returned).setScoreText(event);
      assert.equal(returned.saveToString(), before, label + ' reverse Rust edit');
      second(returned).setScoreText(sibling);
      assert.equal(returned.saveToString(), canonical, label + ' unrelated XML changed');
    },
  };
}

// These projects have no GenericScore in the first placement. Keep their
// Score intact and exchange instrument edits through the arrangement harness.
function instrumentExchange(source, path, compilePair) {
  const instrument = (project, index) => project.getArrangement().getInstrument(index);
  const first = instrument(source, 0);
  const second = instrument(source, 1);
  const voice = first.getText();
  const output = second.getText();
  const canonical = source.saveToString();
  const initial = compilePair(source, () => source.saveToString());
  const changedVoice = voice.replace(/ampdb\(p[56]\)/, '$& * 0.5');
  const text = path.endsWith('/pianoRoll.blue')
    ? output.replaceAll(' * .4', ' * .2')
    : output.replace('ampdb(p5)', 'ampdb(p5) * 0.5');
  assert.notEqual(changedVoice, voice, path);
  assert.notEqual(text, output, path);
  first.setText(changedVoice);
  const before = source.saveToString();
  const edit = {
    target: '2',
    text,
    comment: second.getComment(),
    globalOrc: second.getGlobalOrc(),
    globalSco: second.getGlobalSco(),
  };
  return {
    before,
    arrangementSteps: [{ edit }],
    verifyExchange(returned, { before: handoff, reopened }, label) {
      assert.equal(handoff.xml, before, label + ' TypeScript handoff');
      assert.equal(instrument(returned, 0).getText(), changedVoice, label);
      assert.equal(instrument(returned, 1).getText(), text, label);
      const regenerated = compilePair(returned, () => returned.saveToString());
      for (const method of ['toCSD', 'toDiskCSD']) {
        assert.notEqual(handoff.csd[method], initial[method], label + ' TypeScript edit ' + method);
        assert.notEqual(regenerated[method], handoff.csd[method], label + ' Rust edit ' + method);
      }
      assert.deepEqual(regenerated, reopened.csd, label + ' return');
      instrument(returned, 1).setText(output);
      assert.equal(returned.saveToString(), before, label + ' reverse Rust edit');
      instrument(returned, 0).setText(voice);
      assert.equal(returned.saveToString(), canonical, label + ' unrelated XML changed');
    },
  };
}

// Use the verified host save, not the TypeScript prediction. Replaying the
// original Rust operation then reverses just this last TypeScript edit.
export function returnEdit(fixture, result, load, compilePair, instrumentReference) {
  const label = fixture.name + ' return edit';
  const xml = result.arrangement?.reopened.xml ?? result.edited;
  const diagnostics = result.arrangement?.diagnostics ?? result.reopen;
  const previous = result.arrangement?.reopened.csd ?? result.csd.at(-1);
  const project = load(xml, diagnostics);
  const save = () => project.saveToString();
  if (result.arrangement) {
    const instrument = project.getArrangement().getInstrument(1);
    const text = instrument.getText();
    const quieter = fixture.name.endsWith('/pianoRoll.blue')
      ? text.replaceAll(' * .2', ' * .1')
      : text.replace('ampdb(p5) * 0.5', 'ampdb(p5) * 0.25');
    assert.notEqual(quieter, text, label);
    instrument.setText(quieter);
  } else {
    const event = project.getScore()[0][0][0];
    const text = event.getScoreText();
    const shorter = text.replace(
      /^(i-?1 0\.125) (1|0\.01) /,
      (_, start, duration) => start + ' ' + Number(duration) / 2 + ' ',
    );
    assert.notEqual(shorter, text, label);
    event.setScoreText(shorter);
  }
  const edited = save();
  const csd = compilePair(project, save);
  for (const method of ['toCSD', 'toDiskCSD'])
    assert.notEqual(csd[method], previous[method], label + ' ' + method);
  const reopened = load(edited, diagnostics);
  assert.equal(reopened.saveToString(), edited, label + ' TypeScript re-save');
  assert.deepEqual(
    compilePair(reopened, () => reopened.saveToString()),
    csd,
    label,
  );
  const expected = result.arrangement
    ? {
        ...result,
        arrangement: {
          ...result.arrangement,
          before: { xml: edited, csd, targets: instrumentReference(reopened) },
        },
      }
    : { ...result, before: edited, csd: [csd, csd, previous, previous] };
  return {
    fixture: { ...fixture, xml: edited },
    verify: (actual) => assert.deepEqual(actual, expected, label + ' and Rust restoration'),
  };
}
