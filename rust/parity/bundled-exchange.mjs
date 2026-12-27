// Only these reviewed bytes may enter this live comparison. No project commands
// or scripts are executed. Keep approval independent of generation-manifest.json.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

const examples = [
  ['mixer', '23c69812998a56980badba939078ad1cd9c234f5372ff8b0608fea6fef63fd9e', 1, 0],
  ['blueLiveMidi', 'cddcbf3ef832c5705f98f02a425908a2650929780bde4a39cb5d7a2d8c2f405d', 0, 1],
];

export function reviewedExamples(read = readFileSync) {
  return examples.map(([file, sha256, layer, index]) => {
    const path = 'packages/blue-app/assets/examples/features/' + file + '.blue';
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
