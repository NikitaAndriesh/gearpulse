import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  ASCII_ROWS,
  DEFAULT_ASCII_BACKDROP_SETTINGS,
  asciiColumns,
  asciiGlowRows,
  asciiRowAlpha,
  asciiRowTiming,
  asciiSeedFrom,
  asciiSessionSeed,
  asciiSweepOffset,
  asciiSweepRuns,
  backdropReadabilityAttenuation,
  buildWordmarkMoat,
  clampBackdropIntensity,
  computeBackdropGrid,
  computeWordmarkBox,
  createRippleState,
  downsampleAlphaMask,
  nextAsciiField,
  pushRipplePoint,
  sampleRippleAt,
  stepRipples,
  wordmarkPulse,
} from "./ascii.ts";

type Golden = {
  rows: number;
  cases: Array<{ cols: number; seed: [number, number]; lines: string[] }>;
  seeds: Array<{ n: number; seed: [number, number] }>;
  columns: Array<{ width: number; cols: number }>;
  alpha: Array<{ position: number; alpha: number }>;
  sweep: Array<{ delta: number; position: number; offset: number }>;
};

const golden = JSON.parse(readFileSync(new URL("./ascii-golden.json", import.meta.url), "utf8")) as Golden;
const f32 = Math.fround;

test("the field matches the native Rust output line for line", () => {
  assert.equal(golden.rows, ASCII_ROWS);
  for (const sample of golden.cases) {
    const seed: [number, number] = [f32(sample.seed[0]), f32(sample.seed[1])];
    assert.deepEqual(asciiGlowRows(sample.cols, ASCII_ROWS, seed), sample.lines, `cols ${sample.cols} seed ${seed}`);
  }
});

test("seeds, columns, fade and sweep match the native recipe", () => {
  for (const { n, seed } of golden.seeds) {
    assert.deepEqual(asciiSeedFrom(n), [f32(seed[0]), f32(seed[1])], `seed ${n}`);
  }
  for (const { width, cols } of golden.columns) assert.equal(asciiColumns(width), cols, `width ${width}`);
  for (const { position, alpha } of golden.alpha) assert.equal(asciiRowAlpha(f32(position)), f32(alpha));
  for (const { delta, position, offset } of golden.sweep) {
    assert.equal(asciiSweepOffset(f32(delta), f32(position)), f32(offset), `delta ${delta} position ${position}`);
  }
});

test("the seed is chosen once per page session", () => {
  const first = asciiSessionSeed();
  assert.deepEqual(asciiSessionSeed(), first);
  assert.ok(Number.isFinite(first[0]) && Number.isFinite(first[1]));
});

test("rows regenerate only when the column count changes", () => {
  const seed: [number, number] = [f32(0.31), f32(0.77)];
  const a = nextAsciiField(null, 1440, seed);
  assert.equal(a.cols, 91);
  assert.equal(a.rows.length, ASCII_ROWS);
  assert.equal(nextAsciiField(a, 1441, seed), a, "same column count keeps the same field");
  const b = nextAsciiField(a, 1920, seed);
  assert.notEqual(b, a);
  assert.equal(b.cols, 104);
  assert.deepEqual(b.rows, asciiGlowRows(104, ASCII_ROWS, seed));
});

test("each row sweeps in once, top rows first, inside 520 ms", () => {
  const top = asciiRowTiming(0);
  const bottom = asciiRowTiming(ASCII_ROWS - 1);
  assert.ok(top.delayMs < bottom.delayMs);
  assert.ok(Math.abs(top.durationMs - 0.45 * 520) < 1e-9);
  assert.ok(bottom.delayMs + bottom.durationMs <= 520 + 1e-9);
  assert.ok(Math.abs(top.alpha - asciiRowAlpha(f32(0.5 / ASCII_ROWS))) < 1e-9);
});

test("reduced motion and the animations preference stop the sweep", () => {
  assert.equal(asciiSweepRuns({ reducedMotion: false, prefersReducedMotion: false }), true);
  assert.equal(asciiSweepRuns({ reducedMotion: true, prefersReducedMotion: false }), false);
  assert.equal(asciiSweepRuns({ reducedMotion: false, prefersReducedMotion: true }), false);
});

test("OS reduced motion can override the sweep without a component rerender", () => {
  const css = readFileSync(new URL("../styles/shell.css", import.meta.url), "utf8");
  const selector = css.match(/([^\n{}]+)\{\s*animation:\s*om-ascii-sweep/)?.[1];
  assert.ok(selector, "sweep rule");
  const specificity = (selector.replace(/:where\([^)]*\)/g, "").match(/\.[\w-]+/g) ?? []).length;
  assert.ok(specificity <= 1, "the later media rule must win the cascade");
});

test("the rendered sweep uses the native cubic curve", () => {
  const css = readFileSync(new URL("../styles/shell.css", import.meta.url), "utf8");
  const curve = css.match(/animation:\s*om-ascii-sweep\s+234ms\s+cubic-bezier\(([^)]+)\)/);
  assert.ok(curve, "one-shot row sweep");
  const [x1, y1, x2, y2] = curve[1]!.split(",").map(Number);
  for (const t of [0.1, 0.25, 0.5, 0.75, 0.9]) {
    const rest = 1 - t;
    const x = 3 * rest * rest * t * x1! + 3 * rest * t * t * x2! + t * t * t;
    const y = 3 * rest * rest * t * y1! + 3 * rest * t * t * y2! + t * t * t;
    assert.ok(Math.abs(x - t) < 1e-11, `native linear time at ${t}: ${x}`);
    assert.ok(Math.abs(y - (1 - rest ** 3)) < 1e-11, `native ease-out at ${t}: ${y}`);
  }
});

test("backdrop grid and wordmark box scale cleanly across window sizes", () => {
  const desktop = computeBackdropGrid(1280, 800);
  assert.equal(desktop.cols, 107);
  assert.equal(desktop.rows, 58);
  assert.equal(desktop.cellW, 12);
  assert.equal(desktop.cellH, 14);

  const zero = computeBackdropGrid(0, -10);
  assert.equal(zero.cols, 0);
  assert.equal(zero.rows, 0);

  const box1280 = computeWordmarkBox(1280, 800);
  const box900 = computeWordmarkBox(900, 600);
  const tiny = computeWordmarkBox(160, 120);
  assert.equal(box1280.visible, true);
  assert.equal(box900.visible, true);
  assert.ok(box1280.fontPx > box900.fontPx);
  assert.ok(box1280.centerY > 600);
  assert.equal(tiny.visible, false);
});

test("downsampleAlphaMask maps offscreen RGBA alpha into reusable cell mask", () => {
  const width = 24;
  const height = 28;
  const grid = computeBackdropGrid(width, height);
  assert.equal(grid.cols, 2);
  assert.equal(grid.rows, 2);

  const rgba = new Uint8ClampedArray(width * height * 4);
  // Paint solid alpha in top-left cell (col 0, row 0) and half alpha in bottom-right cell (col 1, row 1).
  for (let y = 0; y < 14; y++) {
    for (let x = 0; x < 12; x++) {
      rgba[(y * width + x) * 4 + 3] = 255;
    }
  }
  for (let y = 14; y < 28; y++) {
    for (let x = 12; x < 24; x++) {
      rgba[(y * width + x) * 4 + 3] = 128;
    }
  }

  const first = downsampleAlphaMask(rgba, width, height, grid);
  assert.equal(first.length, 4);
  assert.ok(first[0]! > 0.99, `top-left mask ${first[0]}`);
  assert.equal(first[1], 0);
  assert.equal(first[2], 0);
  assert.ok(Math.abs(first[3]! - 128 / 255) < 0.02, `bottom-right mask ${first[3]}`);

  // Reuses passed Float32Array buffer when dimensions match.
  const reused = downsampleAlphaMask(rgba, width, height, grid, first);
  assert.equal(reused, first);

  const moat = buildWordmarkMoat(first, 2, 2);
  assert.equal(moat[0], 0);
  assert.ok(moat[1]! > 0.9, "neighbor cell receives moat attenuation");
});

test("ripple state spawns waves on movement, expands outward, and decays smoothly", () => {
  const state = createRippleState();
  assert.equal(pushRipplePoint(state, 100, 100), true);
  assert.equal(state.hasPointer, true);
  assert.equal(state.cursorEnergy, 1);

  // Tiny jitter within spacing does not spawn a second ring, but keeps cursor energized.
  assert.equal(pushRipplePoint(state, 105, 104, 26), false);
  // Larger move spawns a new ripple.
  assert.equal(pushRipplePoint(state, 150, 100, 26), true);

  const nearCursor = sampleRippleAt(state, 150, 100);
  assert.ok(nearCursor.glow > 0.9, `expected strong cursor glow, got ${nearCursor.glow}`);

  // Step forward 0.25s: first ring expands to ~57.5px radius from (100,100).
  stepRipples(state, 0.25);
  const onRing = sampleRippleAt(state, 100 + 57.5, 100);
  assert.ok(onRing.wave > 0.15, `expected expanding wave at ring radius, got ${onRing.wave}`);
  assert.ok(state.cursorEnergy < 1 && state.cursorEnergy > 0.4);

  // Step forward until full decay (> 2 seconds).
  for (let i = 0; i < 12; i++) stepRipples(state, 0.2);
  assert.equal(state.cursorEnergy, 0);
  assert.equal(state.ripples.every((r) => !r.active), true);
  const settled = sampleRippleAt(state, 150, 100);
  assert.equal(settled.glow, 0);
  assert.equal(settled.wave, 0);
});

test("wordmark pulse, readability attenuation, and intensity clamping behave predictably", () => {
  assert.equal(wordmarkPulse(1.23, true), 1);
  const p = wordmarkPulse(0, false);
  assert.ok(p >= 0.78 && p <= 1);

  assert.ok(backdropReadabilityAttenuation(0.5, 0.43) < backdropReadabilityAttenuation(0.05, 0.9));
  assert.equal(clampBackdropIntensity(Number.NaN), DEFAULT_ASCII_BACKDROP_SETTINGS.intensity);
  assert.equal(clampBackdropIntensity(5), 25);
  assert.equal(clampBackdropIntensity(300), 150);
  assert.equal(clampBackdropIntensity(80.4), 80);
});
