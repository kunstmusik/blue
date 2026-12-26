// The sparse project has no Mixer. The canonical variant supplies a full
// Mixer with stable parameter identities for the two-owner cases.
export function panningCases({ add, sparse, canonical }) {
  const legacy = 'panningEnabled="true" panLawDb="-6" panOffCenterBoost="true"';
  const test = (name, score, mixer, reject = false) => {
    const source =
      mixer === undefined ? sparse : canonical.replace(/<mixer [^>]*>/, `<mixer ${mixer}>`);
    add('historical panning ' + name, source.replace(/<score\b/, `<score ${score}`), {
      reject,
      compile: null,
    });
  };
  test('missing Mixer', legacy);
  test('single field', 'panLawDb="-4.5"');
  test('partial overlap', legacy, 'panLawDb="-3"');
  test(
    'equivalent tokens',
    'panningEnabled=" TRUE " panLawDb="-45e-1"',
    'panningEnabled="true" panLawDb="-4.50"',
  );
  test('signed zero', 'panLawDb="-0"', 'panLawDb="0"');
  test(
    'all conflict',
    'panOffCenterBoost="false" panLawDb=" -6.0 " panningEnabled="TRUE"',
    'panningEnabled="false" panLawDb="-3" panOffCenterBoost="true"',
  );
  test('invalid old boolean', 'panningEnabled="1"', legacy, true);
  test('invalid old law', 'panLawDb="-5"', legacy, true);
  test('invalid current law', legacy, 'panLawDb="-3dB"', true);
  test('invalid current boost', legacy, 'panOffCenterBoost=""', true);
  test('both invalid', 'panLawDb="junk"', 'panLawDb="-5"', true);
  test('conflict before error', 'panningEnabled="false" panLawDb="bad"', legacy, true);
  test('validate even without old field', 'panLawDb="-3"', 'panningEnabled="0"', true);
}
