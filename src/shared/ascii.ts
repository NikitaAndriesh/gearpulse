const f32 = Math.fround;

export const ASCII_RAMP = " .:-=+*#%@";
export const ASCII_ROWS = 40;
export const ASCII_MIN_COLS = 24;
export const ASCII_MAX_COLS = 104;
export const ASCII_FONT_PX = 11;
export const ASCII_LINE = 1.4;
export const ASCII_SWEEP_MS = 520;
export const ASCII_SWEEP_OFFSET = 220;
export const ASCII_SWEEP_STAGGER = 0.55;

const SHARE = f32(0.42);
const CELL_WIDTH = f32(f32(ASCII_FONT_PX) * f32(0.6));
const ALPHA = f32(0.24);
const FADE_SPAN = f32(1 - f32(0.55));
const STAGGER = f32(ASCII_SWEEP_STAGGER);
const SWEEP_SPAN = f32(1 - STAGGER);
const CELL_ASPECT = f32(0.43);
const ORIGIN_X = f32(1.02);
const ORIGIN_Y = f32(-0.04);
const REACH = f32(0.62);
const GLOW_POWER = f32(1.1);
const GRID_COLS = f32(14);

export type AsciiSeed = readonly [number, number];
export type AsciiField = { cols: number; seed: AsciiSeed; rows: string[] };

function lattice(x: number, y: number): number {
  let h = (Math.imul(x | 0, 0x9e3779b1) ^ Math.imul(y | 0, 0x85ebca77)) >>> 0;
  h = (h ^ (h >>> 15)) >>> 0;
  h = Math.imul(h, 0x2c1b3c6d) >>> 0;
  h = (h ^ (h >>> 12)) >>> 0;
  h = Math.imul(h, 0x297a2d39) >>> 0;
  h = (h ^ (h >>> 15)) >>> 0;
  return f32((h & 0xffff) / 65535);
}

function smooth(t: number): number {
  return f32(f32(t * t) * f32(3 - f32(2 * t)));
}

function lerp(a: number, b: number, t: number): number {
  return f32(a + f32(f32(b - a) * t));
}

function valueNoise(x: number, y: number): number {
  const xf = Math.floor(x);
  const yf = Math.floor(y);
  const fx = smooth(f32(x - xf));
  const fy = smooth(f32(y - yf));
  const top = lerp(lattice(xf, yf), lattice(xf + 1, yf), fx);
  const bottom = lerp(lattice(xf, yf + 1), lattice(xf + 1, yf + 1), fx);
  return lerp(top, bottom, fy);
}

export function asciiGlowRows(cols: number, rows: number, seed: AsciiSeed): string[] {
  const len = ASCII_RAMP.length;
  const gridRows = Math.max(2, Math.round(f32(f32(GRID_COLS * rows) / f32(Math.max(cols, 1) * CELL_ASPECT))));
  const ox = f32(ORIGIN_X * cols);
  const oy = f32(ORIGIN_Y * rows);
  const radius = f32(f32(REACH * cols) * CELL_ASPECT);
  const lines: string[] = [];
  for (let y = 0; y < rows; y++) {
    let line = "";
    for (let x = 0; x < cols; x++) {
      const d = f32(f32(Math.hypot(f32(f32(x - ox) * CELL_ASPECT), f32(y - oy))) / radius);
      const glow = f32(Math.pow(Math.max(f32(1 - d), 0), GLOW_POWER));
      const noise = valueNoise(
        f32(f32(f32(x / cols) * GRID_COLS) + seed[0]),
        f32(f32(f32(y / rows) * gridRows) + seed[1]),
      );
      const jitter = f32(f32(lattice(x + 7919, y - 104_729) - 0.5) * f32(0.06));
      const level = f32(f32(glow * f32(f32(0.6) + f32(f32(0.4) * noise))) + jitter);
      const index = Math.min(Math.max(Math.floor(f32(f32(level * len) * f32(1.35))), 0), len - 1);
      line += ASCII_RAMP[index];
    }
    lines.push(line.trimEnd());
  }
  return lines;
}

export function asciiColumns(viewportWidth: number): number {
  const raw = Math.trunc(f32(f32(f32(viewportWidth) * SHARE) / CELL_WIDTH));
  return Math.min(Math.max(Number.isFinite(raw) ? Math.max(raw, 0) : 0, ASCII_MIN_COLS), ASCII_MAX_COLS);
}

export function asciiRowAlpha(position: number): number {
  const s = Math.min(Math.max(f32(f32(1 - position) / FADE_SPAN), 0), 1);
  return f32(f32(f32(ALPHA * s) * s) * f32(3 - f32(2 * s)));
}

export function asciiSweepOffset(delta: number, position: number): number {
  const local = Math.min(Math.max(f32(f32(delta - f32(position * STAGGER)) / SWEEP_SPAN), 0), 1);
  const rest = f32(1 - local);
  const eased = f32(1 - f32(f32(rest * rest) * rest));
  return f32(f32(1 - eased) * ASCII_SWEEP_OFFSET);
}

export function asciiSeedFrom(nanos: number): [number, number] {
  const n = nanos >>> 0;
  return [f32(f32(n % 997) * f32(1.37)), f32(f32(Math.floor(n / 997) % 991) * f32(0.73))];
}

let sessionSeed: [number, number] | null = null;

export function asciiSessionSeed(): [number, number] {
  if (!sessionSeed) {
    const bits = new Uint32Array(1);
    globalThis.crypto.getRandomValues(bits);
    sessionSeed = asciiSeedFrom(bits[0]!);
  }
  return sessionSeed;
}

export function nextAsciiField(previous: AsciiField | null, viewportWidth: number, seed: AsciiSeed): AsciiField {
  const cols = asciiColumns(viewportWidth);
  if (previous && previous.cols === cols && previous.seed === seed) return previous;
  return { cols, seed, rows: asciiGlowRows(cols, ASCII_ROWS, seed) };
}

export function asciiRowTiming(index: number): { position: number; alpha: number; delayMs: number; durationMs: number } {
  const position = f32(f32(index + 0.5) / ASCII_ROWS);
  return {
    position,
    alpha: asciiRowAlpha(position),
    delayMs: position * ASCII_SWEEP_STAGGER * ASCII_SWEEP_MS,
    durationMs: (1 - ASCII_SWEEP_STAGGER) * ASCII_SWEEP_MS,
  };
}

export function asciiSweepRuns({ reducedMotion, prefersReducedMotion }: { reducedMotion: boolean; prefersReducedMotion: boolean }): boolean {
  return !reducedMotion && !prefersReducedMotion;
}

// ---------------------------------------------------------------------------
// Full-window animated ASCII backdrop: grid, noise drift, wordmark mask,
// pointer ripples, and persistent UI settings.
// ---------------------------------------------------------------------------

export const ASCII_BACKDROP_CELL_W = 12;
export const ASCII_BACKDROP_CELL_H = 14;
export const ASCII_BACKDROP_FONT_PX = 11;
export const ASCII_BACKDROP_WORDMARK = "GearPulse";
export const ASCII_BACKDROP_MAX_RIPPLES = 12;
export const ASCII_BACKDROP_STORAGE_KEY = "gearpulse-ascii-backdrop-v1";
export const ASCII_BACKDROP_EVENT = "gearpulse-ascii-backdrop-change";

export interface AsciiBackdropSettings {
  enabled: boolean;
  /** 25..150 percent multiplier around the theme's baseline opacity. */
  intensity: number;
}

export const DEFAULT_ASCII_BACKDROP_SETTINGS: AsciiBackdropSettings = {
  enabled: true,
  intensity: 100,
};

export interface AsciiBackdropGrid {
  cols: number;
  rows: number;
  cellW: number;
  cellH: number;
  offsetX: number;
  offsetY: number;
}

export interface WordmarkBox {
  fontPx: number;
  centerX: number;
  centerY: number;
  visible: boolean;
}

export interface AsciiRipple {
  x: number;
  y: number;
  age: number;
  strength: number;
  active: boolean;
}

export interface AsciiRippleState {
  pointerX: number;
  pointerY: number;
  hasPointer: boolean;
  cursorEnergy: number;
  lastSpawnX: number;
  lastSpawnY: number;
  hasLastSpawn: boolean;
  nextIndex: number;
  ripples: AsciiRipple[];
}

export function clampBackdropIntensity(value: unknown): number {
  const num = Number(value);
  if (!Number.isFinite(num)) return DEFAULT_ASCII_BACKDROP_SETTINGS.intensity;
  return Math.min(150, Math.max(25, Math.round(num)));
}

export function loadAsciiBackdropSettings(storage?: Storage): AsciiBackdropSettings {
  try {
    const store = storage ?? (typeof window !== "undefined" ? window.localStorage : undefined);
    if (!store) return { ...DEFAULT_ASCII_BACKDROP_SETTINGS };
    const raw = store.getItem(ASCII_BACKDROP_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_ASCII_BACKDROP_SETTINGS };
    const parsed = JSON.parse(raw) as Partial<AsciiBackdropSettings>;
    return {
      enabled: parsed.enabled !== false,
      intensity: clampBackdropIntensity(parsed.intensity),
    };
  } catch {
    return { ...DEFAULT_ASCII_BACKDROP_SETTINGS };
  }
}

export function saveAsciiBackdropSettings(next: AsciiBackdropSettings, storage?: Storage): AsciiBackdropSettings {
  const clean: AsciiBackdropSettings = {
    enabled: Boolean(next.enabled),
    intensity: clampBackdropIntensity(next.intensity),
  };
  try {
    const store = storage ?? (typeof window !== "undefined" ? window.localStorage : undefined);
    store?.setItem(ASCII_BACKDROP_STORAGE_KEY, JSON.stringify(clean));
  } catch {
    // Ignore quota or private-mode storage failures.
  }
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(ASCII_BACKDROP_EVENT, { detail: clean }));
  }
  return clean;
}

export function computeBackdropGrid(width: number, height: number): AsciiBackdropGrid {
  const safeW = Number.isFinite(width) && width > 0 ? width : 0;
  const safeH = Number.isFinite(height) && height > 0 ? height : 0;
  const cols = safeW > 0 ? Math.ceil(safeW / ASCII_BACKDROP_CELL_W) : 0;
  const rows = safeH > 0 ? Math.ceil(safeH / ASCII_BACKDROP_CELL_H) : 0;
  return {
    cols,
    rows,
    cellW: ASCII_BACKDROP_CELL_W,
    cellH: ASCII_BACKDROP_CELL_H,
    offsetX: Math.floor((safeW - cols * ASCII_BACKDROP_CELL_W) * 0.5),
    offsetY: Math.floor((safeH - rows * ASCII_BACKDROP_CELL_H) * 0.5),
  };
}

/** Computes responsive placement for the subtle lower-area wordmark. */
export function computeWordmarkBox(width: number, height: number): WordmarkBox {
  if (!Number.isFinite(width) || !Number.isFinite(height) || width < 220 || height < 180) {
    return { fontPx: 0, centerX: 0, centerY: 0, visible: false };
  }
  const fontPx = Math.round(Math.min(114, Math.max(36, Math.min(width * 0.105, height * 0.138))));
  return {
    fontPx,
    centerX: Math.round(width * 0.5),
    centerY: Math.round(height * 0.87),
    visible: true,
  };
}

/**
 * Builds a 0..1 quiet moat around wordmark strokes so letterforms formed by
 * denser glyphs stay legible against the drifting ambient noise.
 */
export function buildWordmarkMoat(mask: Float32Array, cols: number, rows: number, out?: Float32Array): Float32Array {
  const total = cols * rows;
  const moat = out && out.length === total ? out : new Float32Array(total);
  moat.fill(0);
  if (total === 0) return moat;

  for (let r = 0; r < rows; r++) {
    const rMin = Math.max(0, r - 1);
    const rMax = Math.min(rows - 1, r + 1);
    const rowOff = r * cols;
    for (let c = 0; c < cols; c++) {
      if (mask[rowOff + c]! >= 0.3) continue;
      const cMin = Math.max(0, c - 1);
      const cMax = Math.min(cols - 1, c + 1);
      let near = 0;
      for (let nr = rMin; nr <= rMax; nr++) {
        const nOff = nr * cols;
        for (let nc = cMin; nc <= cMax; nc++) {
          const m = mask[nOff + nc]!;
          if (m > near) near = m;
        }
      }
      if (near >= 0.3) moat[rowOff + c] = near;
    }
  }
  return moat;
}

/** Downsamples an RGBA pixel buffer (alpha channel) onto the character grid. */
export function downsampleAlphaMask(
  rgba: Uint8ClampedArray,
  imgW: number,
  imgH: number,
  grid: AsciiBackdropGrid,
  out?: Float32Array,
): Float32Array {
  const total = grid.cols * grid.rows;
  const mask = out && out.length === total ? out : new Float32Array(total);
  if (total === 0 || imgW <= 0 || imgH <= 0) {
    mask.fill(0);
    return mask;
  }

  for (let row = 0; row < grid.rows; row++) {
    const y0 = Math.max(0, Math.floor(grid.offsetY + row * grid.cellH));
    const y1 = Math.min(imgH, Math.ceil(grid.offsetY + (row + 1) * grid.cellH));
    const rowOffset = row * grid.cols;
    if (y1 <= y0) {
      mask.fill(0, rowOffset, rowOffset + grid.cols);
      continue;
    }

    for (let col = 0; col < grid.cols; col++) {
      const x0 = Math.max(0, Math.floor(grid.offsetX + col * grid.cellW));
      const x1 = Math.min(imgW, Math.ceil(grid.offsetX + (col + 1) * grid.cellW));
      if (x1 <= x0) {
        mask[rowOffset + col] = 0;
        continue;
      }

      // Sample up to 3x3 points inside the cell for crisp coverage without scanning every pixel.
      const stepX = Math.max(1, Math.floor((x1 - x0) / 3));
      const stepY = Math.max(1, Math.floor((y1 - y0) / 3));
      let sum = 0;
      let peak = 0;
      let count = 0;
      for (let py = y0; py < y1; py += stepY) {
        const pyOff = py * imgW;
        for (let px = x0; px < x1; px += stepX) {
          const alpha = rgba[(pyOff + px) * 4 + 3]! / 255;
          sum += alpha;
          if (alpha > peak) peak = alpha;
          count += 1;
        }
      }
      const avg = count > 0 ? sum / count : 0;
      // Blend average and peak so thin strokes survive downsampling onto a 12x14 grid.
      mask[rowOffset + col] = Math.min(1, avg * 0.65 + peak * 0.35);
    }
  }
  return mask;
}

export function wordmarkPulse(timeSec: number, reducedMotion: boolean): number {
  if (reducedMotion || !Number.isFinite(timeSec)) return 1;
  return 0.78 + 0.22 * (0.5 + 0.5 * Math.sin(timeSec * 1.15));
}

/** Fast smooth 2D noise helper for continuous backdrop shimmer. */
export function sampleBackdropNoise(nx: number, ny: number): number {
  const xf = Math.floor(nx);
  const yf = Math.floor(ny);
  const tx = nx - xf;
  const ty = ny - yf;
  const fx = tx * tx * (3 - 2 * tx);
  const fy = ty * ty * (3 - 2 * ty);
  const n00 = lattice(xf, yf);
  const n10 = lattice(xf + 1, yf);
  const n01 = lattice(xf, yf + 1);
  const n11 = lattice(xf + 1, yf + 1);
  const top = n00 + (n10 - n00) * fx;
  const bottom = n01 + (n11 - n01) * fx;
  return top + (bottom - top) * fy;
}

export function createRippleState(): AsciiRippleState {
  const ripples: AsciiRipple[] = [];
  for (let i = 0; i < ASCII_BACKDROP_MAX_RIPPLES; i++) {
    ripples.push({ x: 0, y: 0, age: 0, strength: 0, active: false });
  }
  return {
    pointerX: 0,
    pointerY: 0,
    hasPointer: false,
    cursorEnergy: 0,
    lastSpawnX: 0,
    lastSpawnY: 0,
    hasLastSpawn: false,
    nextIndex: 0,
    ripples,
  };
}

/** Records a pointer move and spawns a ripple ring when the cursor travels far enough. */
export function pushRipplePoint(state: AsciiRippleState, x: number, y: number, spawnSpacingPx = 26): boolean {
  if (!Number.isFinite(x) || !Number.isFinite(y)) return false;
  state.pointerX = x;
  state.pointerY = y;
  state.hasPointer = true;
  state.cursorEnergy = 1;

  if (!state.hasLastSpawn) {
    state.lastSpawnX = x;
    state.lastSpawnY = y;
    state.hasLastSpawn = true;
    const slot = state.ripples[state.nextIndex]!;
    slot.x = x;
    slot.y = y;
    slot.age = 0;
    slot.strength = 0.7;
    slot.active = true;
    state.nextIndex = (state.nextIndex + 1) % state.ripples.length;
    return true;
  }

  const dx = x - state.lastSpawnX;
  const dy = y - state.lastSpawnY;
  const dist = Math.hypot(dx, dy);
  if (dist < spawnSpacingPx) return false;

  state.lastSpawnX = x;
  state.lastSpawnY = y;
  const slot = state.ripples[state.nextIndex]!;
  slot.x = x;
  slot.y = y;
  slot.age = 0;
  slot.strength = Math.min(1, 0.55 + dist * 0.008);
  slot.active = true;
  state.nextIndex = (state.nextIndex + 1) % state.ripples.length;
  return true;
}

/** Advances ripple expansion and smooth exponential decay over `dtSec`. */
export function stepRipples(state: AsciiRippleState, dtSec: number): void {
  if (!Number.isFinite(dtSec) || dtSec <= 0) return;
  const clampedDt = Math.min(dtSec, 0.25);
  state.cursorEnergy *= Math.exp(-clampedDt * 2.2);
  if (state.cursorEnergy < 0.005) state.cursorEnergy = 0;

  for (let i = 0; i < state.ripples.length; i++) {
    const r = state.ripples[i]!;
    if (!r.active) continue;
    r.age += clampedDt;
    const faded = r.strength * Math.exp(-r.age * 2.6);
    if (faded < 0.015 || r.age > 1.8) {
      r.active = false;
      r.strength = 0;
    }
  }
}

/** Samples combined cursor glow and expanding wave boost (`0..1`) at pixel `(px, py)`. */
export function sampleRippleAt(state: AsciiRippleState, px: number, py: number): { glow: number; wave: number } {
  let glow = 0;
  if (state.hasPointer && state.cursorEnergy > 0.01) {
    const dx = px - state.pointerX;
    const dy = py - state.pointerY;
    const d2 = dx * dx + dy * dy;
    if (d2 < 140 * 140) {
      glow = Math.exp(-d2 / (62 * 62)) * state.cursorEnergy;
    }
  }

  let wave = 0;
  const speed = 230;
  const bandInv = 1 / (2 * 24 * 24);
  for (let i = 0; i < state.ripples.length; i++) {
    const r = state.ripples[i]!;
    if (!r.active) continue;
    const radius = r.age * speed;
    const dist = Math.hypot(px - r.x, py - r.y);
    const delta = dist - radius;
    if (Math.abs(delta) > 64) continue;
    const envelope = r.strength * Math.exp(-r.age * 2.6);
    const ring = Math.exp(-delta * delta * bandInv) * envelope;
    if (ring > wave) wave = ring;
  }

  return { glow, wave };
}

/**
 * Computes content-safe atmospheric vignette factor (`0.42..1.0`): slightly calmer
 * behind the upper-center workspace cards and fuller near edges and lower brand band.
 */
export function backdropReadabilityAttenuation(normX: number, normY: number): number {
  const cx = (normX - 0.5) * 2;
  const cy = (normY - 0.43) * 2;
  const centerDist = Math.hypot(cx * 0.85, cy);
  const edgeLift = Math.min(1, Math.max(0, (centerDist - 0.32) / 0.85));
  return 0.5 + 0.5 * edgeLift;
}
