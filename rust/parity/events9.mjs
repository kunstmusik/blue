export function eventCases({ add, canonical, replace }) {
  for (const [name, score] of [
    ['explicit carry before relative starts', 'i1.01 0 -0.5 330 0.20&#10;i1.02 + . .&#10;i. . . .'],
    [
      'numeric expression precedence',
      'i[2-1] [1 / 2] [-.5 * 2] [(3+1)*2e-1] [-2**2] [2**3**2] [2**-2] 0.10',
    ],
    ['turnoff event and score macro', 'i1.01 0 1 440 $VELO.&#10;i-1.01 + 0.01'],
  ]) {
    add(name, replace(canonical, '<score>i1 0 2 440 0.2</score>', '<score>' + score + '</score>'));
  }
  const op = (kind, field, value) =>
    `<noteProcessor type="blue.noteProcessor.${kind}Processor"><pfield>${field}</pfield><value>${value}</value></noteProcessor>`;
  add(
    'replace macro and update cached duration',
    replace(
      canonical,
      '</soundLayer>',
      `<soundObject type="blue.soundObject.GenericScore"><timeBehavior>2</timeBehavior>
       <noteProcessorChain>${op('Equals', 4, 440)}${op('Equals', 3, 2)}${op('Add', 3, 1)}</noteProcessorChain>
       <score>i1 0 -1 $VELO.</score></soundObject></soundLayer>`,
    ),
  );
}
