import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import type { SoundAutomationParameterSnapshot } from '../../shared/project-editor';
import { SoundAutomationPanel } from '../components/workbench/panels/score-object/editors/SoundAutomationPanel';

function parameter(
  name: string,
  points: Array<{ x: number; y: number }>,
): SoundAutomationParameterSnapshot {
  return {
    parameterId: name,
    name,
    label: name,
    automationEnabled: true,
    value: 0.5,
    minimum: 0,
    maximum: 1,
    curve: 'LINEAR',
    points,
  };
}

describe('Machine automation UI', () => {
  it('renders the automation selector and all enabled lines', () => {
    const parameters = [
      parameter('grainrate', [
        { x: 0, y: 0.25 },
        { x: 0.5, y: 0.75 },
        { x: 1, y: 0.4 },
      ]),
      parameter('grainsize', [
        { x: 0, y: 0.6 },
        { x: 0.75, y: 0.2 },
        { x: 1, y: 0.5 },
      ]),
    ];
    const html = renderToStaticMarkup(
      <SoundAutomationPanel
        parameters={parameters}
        onAutomationPatch={vi.fn()}
        startTimeBeats={2}
        durationBeats={8}
      />,
    );
    expect(html).toContain('Automations');
    expect(html).toContain('Edit');
    expect((html.match(/<polyline/g) || []).length).toBeGreaterThanOrEqual(2);
    expect(html).toMatch(/<circle[^>]*fill="#000000"/);
  });
});
