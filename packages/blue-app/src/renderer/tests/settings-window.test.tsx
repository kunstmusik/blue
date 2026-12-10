// @vitest-environment jsdom

import React from 'react';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { describe, expect, it, vi, beforeEach, afterEach } from 'vite-plus/test';
import { chooseAppSelectOption } from './app-select-test-utils';
import SettingsApp from '../components/settings/SettingsApp';
import { createDefaultProgramSettings } from '../../shared/program-settings';
import type { ProgramSettingsSnapshot } from '../../shared/program-settings';

const defaultSettings = createDefaultProgramSettings('darwin');
let settingsCloseRequest: (() => void) | null = null;

const mockBlueAPI = {
  getProgramSettings: vi.fn(() => Promise.resolve({ ...defaultSettings })),
  saveProgramSettings: vi.fn((s: ProgramSettingsSnapshot) =>
    Promise.resolve({ ok: true, snapshot: s }),
  ),
  resetProgramSettingsPanel: vi.fn((panel: string) => Promise.resolve({ ...defaultSettings })),
  getProgramSettingsUsageMatrix: vi.fn(() => Promise.resolve([])),
  syncLegacyRendererSettings: vi.fn(() => Promise.resolve({ ...defaultSettings })),
  openSettingsWindow: vi.fn(() => Promise.resolve()),
  onSettingsCloseRequest: vi.fn((callback: () => void) => {
    settingsCloseRequest = callback;
    return () => {
      if (settingsCloseRequest === callback) settingsCloseRequest = null;
    };
  }),
  confirmSettingsClose: vi.fn(() => Promise.resolve<'yes' | 'no' | 'cancel'>('cancel')),
  resolveSettingsClose: vi.fn(),
  getOscServerSnapshot: vi.fn(() =>
    Promise.resolve({
      phase: 'listening',
      preferredPort: 8000,
      activePort: 8000,
      fallbackFrom: null,
      lastBindError: null,
      lastPacketError: null,
      revision: 1,
      updatedAt: new Date().toISOString(),
    }),
  ),
  onOscServerSnapshot: vi.fn(() => () => {}),
};

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  vi.clearAllMocks();
  settingsCloseRequest = null;
  (window as typeof window & { blueAPI: typeof mockBlueAPI }).blueAPI = mockBlueAPI;
  container = document.createElement('div');
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => {
    root.unmount();
  });
  container.remove();
});

describe('settings renderer (044)', () => {
  it('marks only an explicit Project Audio Mode edit for persistence', async () => {
    await act(async () => root.render(<SettingsApp />));
    const panel = Array.from(container.querySelectorAll('nav button')).find(
      (button) => button.textContent === 'Realtime Render',
    )!;
    act(() => panel.click());
    const label = Array.from(container.querySelectorAll('label')).find(
      (label) => label.textContent === 'Project Audio Mode',
    )!;
    const field = document.getElementById(label.htmlFor)!;
    const apply = Array.from(container.querySelectorAll('button')).find(
      (button) => button.textContent === 'Apply',
    )!;
    expect(apply.disabled).toBe(true);
    await chooseAppSelectOption(field, 'Always On');
    expect(apply.disabled).toBe(false);
    await act(async () => apply.click());
    expect(mockBlueAPI.saveProgramSettings).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        realtimeRender: expect.objectContaining({ projectAudioLifetime: 'alwaysOn' }),
      }),
      true,
    );
    expect(apply.disabled).toBe(true);
  });

  it('saves a combined SMPTE format as an atomic default pair', async () => {
    await act(async () => root.render(<SettingsApp />));
    act(() =>
      Array.from(container.querySelectorAll('nav button'))
        .find((button) => button.textContent === 'Project Defaults')!
        .dispatchEvent(new MouseEvent('click', { bubbles: true })),
    );
    const label = Array.from(container.querySelectorAll('label')).find(
      (label) => label.textContent === 'SMPTE Format',
    )!;
    const trigger = document.getElementById(label.htmlFor)!;
    expect(trigger).not.toBeNull();
    await chooseAppSelectOption(trigger, '59.94 fps (DF)');
    const apply = Array.from(container.querySelectorAll('button')).find(
      (button) => button.textContent === 'Apply',
    )!;
    await act(async () => apply.click());
    expect(mockBlueAPI.saveProgramSettings).toHaveBeenCalledWith(
      expect.objectContaining({
        projectDefaults: expect.objectContaining({
          defaultSmpteFrameRate: 59.94,
          defaultSmpteDropFrame: true,
        }),
      }),
      false,
    );
  });

  it('shows the active Java Blue category panels plus MIDI and OSC panels', async () => {
    mockBlueAPI.getProgramSettings.mockResolvedValueOnce({ ...defaultSettings });

    await act(async () => {
      root.render(<SettingsApp />);
    });

    expect(container.textContent).toContain('General');
    expect(container.textContent).toContain('Project Defaults');
    expect(container.textContent).toContain('Playback');
    expect(container.textContent).toContain('Utility');
    expect(container.textContent).toContain('Realtime Render');
    expect(container.textContent).toContain('Disk Render');
    // SPEC 058: MIDI is now an app-wide category (distinct from project MIDI
    // mapping and realtime-render MIDI options).
    expect(container.textContent).toContain('MIDI');
    expect(container.textContent).toContain('OSC');
    expect(container.textContent).toContain('MCP');
    const navButtons = Array.from(container.querySelectorAll('nav button'));
    expect(navButtons.map((button) => button.textContent)).toEqual([
      'General',
      'Project Defaults',
      'Playback',
      'Utility',
      'Realtime Render',
      'Disk Render',
      'MIDI',
      'OSC',
      'MCP',
    ]);
  });

  it('shows General panel by default', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    expect(container.textContent).toContain('Work Directory');
    expect(container.textContent).toContain('Message Colors Enabled');
  });

  it('switches to Project Defaults panel', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    const buttons = Array.from(container.querySelectorAll('button'));
    const pdButton = buttons.find((b) => b.textContent === 'Project Defaults');
    await act(() => {
      pdButton?.click();
    });

    expect(container.textContent).toContain('Default Author');
    expect(container.textContent).toContain('Mixer Enabled');
    expect(container.textContent).toContain('Primary Ruler');
  });

  it('switches to Playback panel', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    const buttons = Array.from(container.querySelectorAll('button'));
    const pbButton = buttons.find((b) => b.textContent === 'Playback');
    await act(() => {
      pbButton?.click();
    });

    expect(container.textContent).toContain('Time Pointer Animation FPS');
    expect(container.textContent).toContain('Score Follows Playback');
  });

  it('switches to Realtime Render panel', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    const buttons = Array.from(container.querySelectorAll('button'));
    const rtButton = buttons.find((b) => b.textContent === 'Realtime Render');
    await act(() => {
      rtButton?.click();
    });

    expect(container.textContent).toContain('Csound Library Override');
    expect(container.textContent).toContain('managed Blue Engine Csound runtime');
    expect(container.textContent).toContain('Audio Driver');
  });

  it('calls saveProgramSettings on Apply after edit', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    const input = container.querySelector('input[placeholder="(default user directory)"]');
    expect(input).toBeInstanceOf(HTMLInputElement);
    await act(() => {
      (input as HTMLInputElement)?.focus();
    });
    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
        input,
        '/new-dir',
      );
      input?.dispatchEvent(new Event('input', { bubbles: true }));
    });

    const applyButton = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'Apply',
    );
    await act(async () => {
      applyButton?.click();
    });
    expect(mockBlueAPI.saveProgramSettings).toHaveBeenCalled();
  });

  it('closes immediately when native close is requested without unsaved settings', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });
    await act(async () => {
      await Promise.resolve();
    });

    await act(async () => {
      settingsCloseRequest?.();
      await Promise.resolve();
    });

    expect(mockBlueAPI.confirmSettingsClose).not.toHaveBeenCalled();
    expect(mockBlueAPI.resolveSettingsClose).toHaveBeenCalledWith('allow');
  });

  it.each([
    ['yes', 'allow', true],
    ['no', 'allow', false],
    ['cancel', 'cancel', false],
  ] as const)(
    'handles an unsaved native close choice: %s',
    async (choice, resolution, shouldSave) => {
      mockBlueAPI.confirmSettingsClose.mockResolvedValueOnce(choice);
      await act(async () => {
        root.render(<SettingsApp />);
      });
      await act(async () => {
        await Promise.resolve();
      });

      const input = container.querySelector(
        'input[placeholder="(default user directory)"]',
      ) as HTMLInputElement;
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
          input,
          '/unsaved-dir',
        );
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
      await act(async () => {
        settingsCloseRequest?.();
        await Promise.resolve();
        await Promise.resolve();
      });

      expect(mockBlueAPI.confirmSettingsClose).toHaveBeenCalledTimes(1);
      expect(mockBlueAPI.saveProgramSettings).toHaveBeenCalledTimes(shouldSave ? 1 : 0);
      expect(mockBlueAPI.resolveSettingsClose).toHaveBeenCalledWith(resolution);
    },
  );

  it('keeps Settings open when applying from the close prompt fails validation', async () => {
    mockBlueAPI.confirmSettingsClose.mockResolvedValueOnce('yes');
    mockBlueAPI.saveProgramSettings.mockResolvedValueOnce({
      ok: false,
      validationIssues: [{ path: 'osc.preferredPort', message: 'Invalid port', severity: 'error' }],
    });
    await act(async () => {
      root.render(<SettingsApp />);
    });
    await act(async () => {
      await Promise.resolve();
    });

    const input = container.querySelector(
      'input[placeholder="(default user directory)"]',
    ) as HTMLInputElement;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
        input,
        '/unsaved-dir',
      );
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(async () => {
      settingsCloseRequest?.();
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(mockBlueAPI.resolveSettingsClose).toHaveBeenCalledWith('cancel');
    expect(container.textContent).toContain('Invalid port');
  });

  it('keeps Settings open when applying from the close prompt throws', async () => {
    mockBlueAPI.confirmSettingsClose.mockResolvedValueOnce('yes');
    mockBlueAPI.saveProgramSettings.mockRejectedValueOnce(new Error('write failed'));
    await act(async () => {
      root.render(<SettingsApp />);
    });
    await act(async () => {
      await Promise.resolve();
    });

    const input = container.querySelector(
      'input[placeholder="(default user directory)"]',
    ) as HTMLInputElement;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
        input,
        '/unsaved-dir',
      );
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(async () => {
      settingsCloseRequest?.();
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(mockBlueAPI.resolveSettingsClose).toHaveBeenCalledWith('cancel');
  });

  it('applies, cancels, and resets the OSC preferred-port draft through Settings', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    const oscButton = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'OSC',
    );
    await act(() => {
      oscButton?.click();
    });
    const input = container.querySelector('input[type="number"]') as HTMLInputElement;
    expect(input.value).toBe('8000');

    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
        input,
        '9100',
      );
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    const cancel = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'Cancel',
    );
    await act(() => {
      cancel?.click();
    });
    expect(mockBlueAPI.saveProgramSettings).not.toHaveBeenCalled();

    const afterCancel = container.querySelector('input[type="number"]') as HTMLInputElement;
    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
        afterCancel,
        '9100',
      );
      afterCancel.dispatchEvent(new Event('input', { bubbles: true }));
    });
    const apply = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'Apply',
    );
    await act(async () => {
      apply?.click();
    });
    expect(mockBlueAPI.saveProgramSettings).toHaveBeenCalledWith(
      expect.objectContaining({
        osc: { preferredPort: 9100 },
      }),
      false,
    );

    const reset = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'Reset Panel',
    );
    await act(async () => {
      reset?.click();
    });
    expect(mockBlueAPI.resetProgramSettingsPanel).toHaveBeenCalledWith('osc');
  });

  it('shows dependency notes on Utility panel', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    const buttons = Array.from(container.querySelectorAll('button'));
    const utilButton = buttons.find((b) => b.textContent === 'Utility');
    await act(() => {
      utilButton?.click();
    });

    expect(container.textContent).toContain('Freeze Flags');
    expect(container.textContent).toContain('managed Blue Engine Csound runtime');
    expect(container.textContent).toContain('SoundFont inspection');
  });

  it('edits Maximum Freeze Jobs on the Utility panel and surfaces its validation issues (SPEC 085)', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    const buttons = Array.from(container.querySelectorAll('button'));
    const utilButton = buttons.find((b) => b.textContent === 'Utility');
    await act(() => {
      utilButton?.click();
    });

    const input = container.querySelector('input[type="number"]') as HTMLInputElement;
    expect(input).toBeInstanceOf(HTMLInputElement);
    expect(input.value).toBe('4');

    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(input, '7');
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });

    const applyButton = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'Apply',
    );

    mockBlueAPI.saveProgramSettings.mockResolvedValueOnce({
      ok: false,
      validationIssues: [
        {
          path: 'utility.freezeMaxJobs',
          message: 'Must be an integer between 1 and 32',
          severity: 'error',
        },
      ],
    });
    await act(async () => {
      applyButton?.click();
    });
    await act(async () => {
      await Promise.resolve();
    });

    expect(mockBlueAPI.saveProgramSettings).toHaveBeenCalledWith(
      expect.objectContaining({ utility: expect.objectContaining({ freezeMaxJobs: 7 }) }),
      false,
    );
    expect(container.textContent).toContain('Must be an integer between 1 and 32');

    await act(async () => {
      applyButton?.click();
    });
    await act(async () => {
      await Promise.resolve();
    });
    expect(mockBlueAPI.saveProgramSettings).toHaveLastReturnedWith(
      Promise.resolve(
        expect.objectContaining({
          snapshot: expect.objectContaining({
            utility: expect.objectContaining({ freezeMaxJobs: 7 }),
          }),
        }),
      ),
    );

    const reset = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'Reset Panel',
    );
    await act(async () => {
      reset?.click();
    });
    expect(mockBlueAPI.resetProgramSettingsPanel).toHaveBeenCalledWith('utility');
  });

  it('keeps invalid Maximum Freeze Jobs drafts for main-process validation (SPEC 085)', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    const utilButton = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'Utility',
    );
    await act(() => {
      utilButton?.click();
    });

    const input = container.querySelector('input[type="number"]') as HTMLInputElement;
    const applyButton = Array.from(container.querySelectorAll('button')).find(
      (b) => b.textContent === 'Apply',
    );
    const validationResult = {
      ok: false,
      validationIssues: [
        {
          path: 'utility.freezeMaxJobs',
          message: 'Must be an integer between 1 and 32',
          severity: 'error' as const,
        },
      ],
    };
    mockBlueAPI.saveProgramSettings.mockResolvedValue(validationResult);

    for (const value of ['0', '1.5', '']) {
      await act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
          input,
          value,
        );
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
      await act(async () => {
        applyButton?.click();
      });
      await act(async () => {
        await Promise.resolve();
      });

      expect(mockBlueAPI.saveProgramSettings).toHaveBeenLastCalledWith(
        expect.objectContaining({ utility: expect.objectContaining({ freezeMaxJobs: value }) }),
        false,
      );
    }

    expect(container.textContent).toContain('Must be an integer between 1 and 32');
  });

  it('uses semantic typography roles across headers, navigation, and controls', async () => {
    await act(async () => {
      root.render(<SettingsApp />);
    });

    const rootDiv = container.querySelector('div.text-role-body');
    expect(rootDiv).toBeTruthy();

    const sectionHeadings = Array.from(container.querySelectorAll('h2'));
    expect(sectionHeadings.length).toBeGreaterThan(0);
    for (const h2 of sectionHeadings) {
      expect(h2.className).toContain('text-role-title-2');
    }

    const footerButtons = Array.from(container.querySelectorAll('div.border-t button'));
    expect(footerButtons.length).toBeGreaterThan(0);
    for (const btn of footerButtons) {
      expect(btn.className).toContain('text-role-body');
    }
  });

  describe('Csound Manual URL setting (SPEC 102)', () => {
    it('displays Csound Manual URL field in General settings with default value and placeholder', async () => {
      await act(async () => {
        root.render(<SettingsApp />);
      });

      const manualInput = container.querySelector(
        'input[placeholder="https://csound.com/manual"]',
      ) as HTMLInputElement;
      expect(manualInput).toBeInstanceOf(HTMLInputElement);
      expect(manualInput.value).toBe('https://csound.com/manual');
      expect(container.textContent).toContain('Csound Manual URL');
      expect(container.textContent).toContain('Base URL for Csound 7 manual documentation');
    });

    it('edits Csound Manual URL and calls saveProgramSettings on Apply', async () => {
      await act(async () => {
        root.render(<SettingsApp />);
      });

      const manualInput = container.querySelector(
        'input[placeholder="https://csound.com/manual"]',
      ) as HTMLInputElement;
      expect(manualInput).toBeTruthy();

      const newUrl = 'file:///Users/stevenyi/csound-manual/';
      await act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
          manualInput,
          newUrl,
        );
        manualInput.dispatchEvent(new Event('input', { bubbles: true }));
      });

      const applyButton = Array.from(container.querySelectorAll('button')).find(
        (b) => b.textContent === 'Apply',
      );
      await act(async () => {
        applyButton?.click();
      });

      expect(mockBlueAPI.saveProgramSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          general: expect.objectContaining({
            csoundManualUrl: newUrl,
          }),
        }),
        false,
      );
    });

    it('resets only the Csound Manual URL draft to the online default', async () => {
      await act(async () => {
        root.render(<SettingsApp />);
      });

      const manualInput = container.querySelector(
        'input[placeholder="https://csound.com/manual"]',
      ) as HTMLInputElement;
      await act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
          manualInput,
          'file:///custom/manual',
        );
        manualInput.dispatchEvent(new Event('input', { bubbles: true }));
      });

      const resetButton = container.querySelector(
        'button[aria-label="Reset Csound Manual URL to default"]',
      ) as HTMLButtonElement;
      expect(resetButton).toBeTruthy();
      expect(resetButton.disabled).toBe(false);

      await act(() => resetButton.click());
      expect(manualInput.value).toBe('https://csound.com/manual');
      expect(resetButton.disabled).toBe(true);

      const applyButton = Array.from(container.querySelectorAll('button')).find(
        (button) => button.textContent === 'Apply',
      );
      await act(async () => applyButton?.click());
      expect(mockBlueAPI.saveProgramSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          general: expect.objectContaining({
            csoundManualUrl: 'https://csound.com/manual',
          }),
        }),
        false,
      );
    });

    it('displays validation error banner when manual URL is rejected', async () => {
      mockBlueAPI.saveProgramSettings.mockResolvedValueOnce({
        ok: false,
        validationIssues: [
          {
            path: 'general.csoundManualUrl',
            message: 'Csound manual URL must use https: or file: protocol',
            severity: 'error',
          },
        ],
      });

      await act(async () => {
        root.render(<SettingsApp />);
      });

      const manualInput = container.querySelector(
        'input[placeholder="https://csound.com/manual"]',
      ) as HTMLInputElement;

      await act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
          manualInput,
          'http://insecure.example.com',
        );
        manualInput.dispatchEvent(new Event('input', { bubbles: true }));
      });

      const applyButton = Array.from(container.querySelectorAll('button')).find(
        (b) => b.textContent === 'Apply',
      );
      await act(async () => {
        applyButton?.click();
      });

      expect(container.textContent).toContain(
        'general.csoundManualUrl: Csound manual URL must use https: or file: protocol',
      );
    });

    it('resets Csound Manual URL on Reset Panel', async () => {
      mockBlueAPI.resetProgramSettingsPanel.mockResolvedValueOnce({
        ...defaultSettings,
        general: {
          ...defaultSettings.general,
          csoundManualUrl: 'https://csound.com/manual',
        },
      });

      await act(async () => {
        root.render(<SettingsApp />);
      });

      const manualInput = container.querySelector(
        'input[placeholder="https://csound.com/manual"]',
      ) as HTMLInputElement;

      // First change to a custom local URL
      await act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set?.call(
          manualInput,
          'file:///custom/path',
        );
        manualInput.dispatchEvent(new Event('input', { bubbles: true }));
      });

      // Now click Reset Panel
      const resetButton = Array.from(container.querySelectorAll('button')).find(
        (b) => b.textContent === 'Reset Panel',
      );
      await act(async () => {
        resetButton?.click();
      });

      expect(mockBlueAPI.resetProgramSettingsPanel).toHaveBeenCalledWith('general');
      expect(manualInput.value).toBe('https://csound.com/manual');
    });
  });
});
