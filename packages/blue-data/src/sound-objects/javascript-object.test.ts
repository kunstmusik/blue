import { beforeAll, expect, it } from 'vite-plus/test';
import { CompileData } from '../compile-data';
import { initializeJavaScriptRuntime, disposeJavaScriptCompileState } from '../javascript-runtime';
import { TimeContext } from '../time/time-context';
import { JavaScriptObject } from './javascript-object';
import { TimeBehavior } from './time-behavior';

beforeAll(initializeJavaScriptRuntime);

it.each(['generateForCSD', 'generateForCSDAsync'] as const)(
  'parses Java-compatible generated score text in %s',
  async (method) => {
    const object = new JavaScriptObject();
    object.setTimeBehavior(TimeBehavior.NONE);
    const score = 'i 1 0 2 "piano; // /* sample */ clip.wav" ; i9 0 1\ni2 2 1 // i8 0 1';
    object.setJavaScriptCode(`score = ${JSON.stringify(score)};`);
    const data = CompileData.createEmptyCompileData();
    try {
      const notes = await object[method](new TimeContext(), data, 0, -1);
      expect(notes.map((note) => note.getPField(1))).toEqual(['1', '2']);
      const note = notes.get(0);
      expect(note.getPField(1)).toBe('1');
      expect(note.getStartTime()).toBe(0);
      expect(note.getSubjectiveDuration()).toBe(2);
      expect(note.getPField(4)).toBe('"piano; // /* sample */ clip.wav"');
      expect(note.getPCount()).toBe(4);
    } finally {
      disposeJavaScriptCompileState(data);
    }
  },
);
