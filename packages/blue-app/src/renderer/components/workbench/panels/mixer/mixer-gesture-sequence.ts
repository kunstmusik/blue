let sequence = 0;

/** Main checks gesture order across Mixer controls in one renderer. */
export function nextMixerGestureSequence(): number {
  sequence += 1;
  return sequence;
}
