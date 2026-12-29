import type { Settings, Waveform, WaveformShape } from './backend/types';

/** What the user chooses from: the two settings behind it are apart only for the sake of older versions. */
export type SeekbarLook = 'line' | WaveformShape;
export const seekbarLook = (settings: Pick<Settings, 'seekbarStyle' | 'waveformShape'>): SeekbarLook =>
  settings.seekbarStyle === 'waveform' ? settings.waveformShape ?? 'bars' : 'line';

const clean = (value: number | undefined) => (Number.isFinite(value) ? Math.abs(value!) : 0);

/** The average loudness of `count` equal parts. */
function averages(values: readonly number[], count: number): number[] {
  return Array.from({ length: count }, (_, index) => {
    const start = Math.min(values.length - 1, Math.floor((index * values.length) / count));
    const end = Math.max(start + 1, Math.floor(((index + 1) * values.length) / count));
    let sum = 0;
    for (let place = start; place < end; place++) sum += clean(values[place]) ** 2;
    return Math.sqrt(sum / (end - start));
  });
}

/** Spreads a song's own range from quiet to loud over 0 to 1. Without that, a song that is loud all the time is a plain block. */
function spread(values: readonly number[]): number[] {
  const sorted = [...values].sort((a, b) => a - b);
  const at = (share: number) => sorted[Math.min(sorted.length - 1, Math.floor(share * sorted.length))];
  const quiet = at(0.08) * 0.6;
  const range = at(0.995) - quiet;
  if (!(range > 0)) return values.map(() => 0);
  // The few places above the range are bent into it instead of being cut off flat.
  const bend = (value: number) => Math.tanh(Math.max(0, (value - quiet) / range) * 1.15);
  const highest = bend(sorted[sorted.length - 1]);
  return values.map(value => bend(value) / highest);
}

const soften = (values: readonly number[]) => values.map((value, index) =>
  ((values[index - 1] ?? value) + 2 * value + (values[index + 1] ?? value)) / 4);

/** The heights (0 to 1) of three shapes that lie on each other: all of the song, its middle and treble, its treble. */
export function waveformShapes(waveform: Waveform, count: number): [number[], number[], number[]] {
  const points = Math.max(2, Math.floor(count));
  const [level, low, middle, high] = [waveform.level, waveform.low, waveform.middle, waveform.high]
    .map(values => values.length ? soften(spread(averages(values, points))) : Array.from({ length: points }, () => 0));
  const shape = (height: (index: number) => number) => level.map((value, index) => height(index) * (0.35 + 0.65 * value));
  return [
    shape(index => Math.max(low[index], middle[index] * 0.78, high[index] * 0.55)),
    shape(index => Math.max(middle[index] * 0.72, high[index] * 0.5)),
    shape(index => high[index] * 0.48),
  ];
}

/** The heights (0 to 1) of `count` bars. In a song that is loud all the time the bars would be nearly equal,
 * so a part of the height only says how a bar compares with the ones around it. */
export function waveformBars(waveform: Waveform, count: number): number[] {
  const bars = Math.max(1, Math.floor(count));
  if (!waveform.level.length) return Array.from({ length: bars }, () => 0);
  const loudness = averages(waveform.level, bars);
  return spread(loudness).map((value, index) => {
    const around = loudness.slice(Math.max(0, index - 4), index + 5);
    const [quietest, loudest] = [Math.min(...around), Math.max(...around)];
    if (!(loudest > 0)) return 0;
    // Bars that differ by less than a tenth are drawn closer together, so that an even tone stays even.
    const difference = (loudest - loudness[index]) / Math.max(loudest - quietest, loudest * 0.1);
    return value ** 1.3 * (1 - 0.5 * difference);
  });
}

/** Bars of 2 pixels with round ends and 2 pixels between them, for the whole width. */
export const barCount = (width: number) => Math.max(1, Math.floor((width + 2) / 4));
export function barsPath(heights: readonly number[], width: number, height: number): string {
  if (!(width > 0) || !(height > 0)) return '';
  const start = Math.max(0, Math.floor((width - heights.length * 4 + 2) / 2));
  return heights.map((value, index) => {
    // Whole pixels above and below the middle keep the ends sharp.
    const half = Math.max(1, Math.round(Math.min(1, clean(value)) * height / 2));
    return `M${start + index * 4} ${height / 2 - half + 1}a1 1 0 0 1 2 0v${2 * half - 2}a1 1 0 0 1 -2 0Z`;
  }).join('');
}

/** One smooth outline around the middle line. It never gets thinner than `thinnest`, so that a silent place can still be clicked. */
export function waveformPath(heights: readonly number[], width: number, height: number, thinnest = 1.5): string {
  if (heights.length < 2 || !(width > 0) || !(height > 0)) return '';
  const round = (value: number) => Math.round(value * 100) / 100;
  const half = heights.map(value => Math.max(thinnest, Math.min(1, clean(value)) * height) / 2);
  const step = width / (heights.length - 1);
  const edge = (side: 1 | -1) => {
    const places = half.map((value, index): [number, number] => [index * step, height / 2 + side * value]);
    if (side === 1) places.reverse();
    // Every point only pulls the line, which runs through the middles between them. So it has no corners.
    const curves = places.slice(1, -1).map(([x, y], index) => {
      const next = places[index + 2];
      const last = index === places.length - 3;
      return `Q${round(x)} ${round(y)} ${round(last ? next[0] : (x + next[0]) / 2)} ${round(last ? next[1] : (y + next[1]) / 2)}`;
    });
    const [first, end] = [places[0], places[places.length - 1]];
    return `${round(first[0])} ${round(first[1])}${curves.join('') || `L${round(end[0])} ${round(end[1])}`}`;
  };
  return `M${edge(-1)}L${edge(1)}Z`;
}
