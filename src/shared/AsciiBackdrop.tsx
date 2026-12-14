import { memo, useEffect, useRef, useState, type ReactNode } from "react";
import {
  ASCII_BACKDROP_EVENT,
  ASCII_BACKDROP_FONT_PX,
  ASCII_BACKDROP_STORAGE_KEY,
  ASCII_BACKDROP_WORDMARK,
  ASCII_RAMP,
  asciiSessionSeed,
  backdropReadabilityAttenuation,
  buildWordmarkMoat,
  clampBackdropIntensity,
  computeBackdropGrid,
  computeWordmarkBox,
  createRippleState,
  downsampleAlphaMask,
  loadAsciiBackdropSettings,
  pushRipplePoint,
  sampleBackdropNoise,
  sampleRippleAt,
  stepRipples,
  wordmarkPulse,
  type AsciiBackdropGrid,
  type AsciiBackdropSettings,
} from "./ascii";

export interface AsciiBackdropProps {
  /** Overrides the stored on/off setting when provided. */
  enabled?: boolean;
  /** Overrides the stored intensity (25..150) when provided. */
  intensity?: number;
  /** Honors app-level reduced-motion preference in addition to OS media query. */
  reducedMotion?: boolean;
  /** Text rendered inside the ASCII density field, or `false` to omit. */
  wordmark?: string | false;
  className?: string;
}

export interface AsciiBackdropPerfSnapshot {
  cols: number;
  rows: number;
  dpr: number;
  frames: number;
  lastFrameMs: number;
  avgFrameMs: number;
  estimatedFps: number;
}

interface BackdropThemeTokens {
  accentRgb: string;
  fontFamily: string;
  baseAlpha: number;
  wordAlpha: number;
  cursorAlpha: number;
}

const ATLAS_LEVELS = 14;
const TARGET_FRAME_MS = 30; // Caps at ~30 fps on 60 Hz displays (skips every second vsync).
const GLYPH_COUNT = ASCII_RAMP.length - 1; // Index 0 is space and is skipped during draw.

function readNumberVar(style: CSSStyleDeclaration, name: string, fallback: number): number {
  const raw = Number.parseFloat(style.getPropertyValue(name));
  return Number.isFinite(raw) ? raw : fallback;
}

function readThemeTokens(element: HTMLElement): BackdropThemeTokens {
  const style = getComputedStyle(element);
  const accentRaw = style.getPropertyValue("--accent-rgb").trim();
  const accentRgb = /^\d+\s+\d+\s+\d+$/.test(accentRaw) ? accentRaw : "93 222 137";
  const fontFamily = style.getPropertyValue("--font-ascii").trim() || '"Cascadia Mono", ui-monospace, monospace';
  return {
    accentRgb,
    fontFamily,
    baseAlpha: readNumberVar(style, "--ascii-base-alpha", 0.16),
    wordAlpha: readNumberVar(style, "--ascii-word-alpha", 0.28),
    cursorAlpha: readNumberVar(style, "--ascii-cursor-alpha", 0.44),
  };
}

function systemReducedMotion(): boolean {
  try {
    return typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  } catch {
    return false;
  }
}

function publishPerf(snapshot: AsciiBackdropPerfSnapshot): void {
  try {
    (window as Window & { __gearpulseAsciiPerf?: AsciiBackdropPerfSnapshot }).__gearpulseAsciiPerf = snapshot;
  } catch {
    // Ignore non-writable window environments.
  }
}

/**
 * Full-window animated ASCII backdrop. Mounts once per window behind UI content
 * (`position: fixed; z-index: 0; pointer-events: none`).
 */
export const AsciiBackdrop = memo(function AsciiBackdrop({
  enabled,
  intensity,
  reducedMotion = false,
  wordmark = ASCII_BACKDROP_WORDMARK,
  className,
}: AsciiBackdropProps): ReactNode {
  const hostRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);

  const [storedSettings, setStoredSettings] = useState<AsciiBackdropSettings>(() => loadAsciiBackdropSettings());
  const [osReducedMotion, setOsReducedMotion] = useState<boolean>(systemReducedMotion);

  useEffect(() => {
    const onCustomChange = (event: Event): void => {
      const detail = (event as CustomEvent<AsciiBackdropSettings>).detail;
      if (detail) {
        setStoredSettings({
          enabled: Boolean(detail.enabled),
          intensity: clampBackdropIntensity(detail.intensity),
        });
      } else {
        setStoredSettings(loadAsciiBackdropSettings());
      }
    };
    const onStorage = (event: StorageEvent): void => {
      if (event.key === null || event.key === ASCII_BACKDROP_STORAGE_KEY) {
        setStoredSettings(loadAsciiBackdropSettings());
      }
    };
    window.addEventListener(ASCII_BACKDROP_EVENT, onCustomChange);
    window.addEventListener("storage", onStorage);
    return () => {
      window.removeEventListener(ASCII_BACKDROP_EVENT, onCustomChange);
      window.removeEventListener("storage", onStorage);
    };
  }, []);

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const update = (): void => setOsReducedMotion(mq.matches);
    update();
    mq.addEventListener("change", update);
    return () => mq.removeEventListener("change", update);
  }, []);

  const isEnabled = enabled ?? storedSettings.enabled;
  const effectiveIntensity = clampBackdropIntensity(intensity ?? storedSettings.intensity) / 100;
  const isStatic = reducedMotion || osReducedMotion;

  useEffect(() => {
    if (!isEnabled) return;
    const host = hostRef.current;
    const canvas = canvasRef.current;
    if (!host || !canvas) return;
    const ctx = canvas.getContext("2d", { alpha: true });
    if (!ctx) return;

    const seed = asciiSessionSeed();
    const rippleState = createRippleState();

    // Offscreen reusable buffers.
    const atlasCanvas = document.createElement("canvas");
    const atlasCtx = atlasCanvas.getContext("2d");
    const maskCanvas = document.createElement("canvas");
    const maskCtx = maskCanvas.getContext("2d", { willReadFrequently: true });

    let viewW = 0;
    let viewH = 0;
    let dpr = 1;
    let grid: AsciiBackdropGrid = computeBackdropGrid(0, 0);
    let maskBuf = new Float32Array(0);
    let moatBuf = new Float32Array(0);
    let attenuationBuf = new Float32Array(0);
    let jitterBuf = new Float32Array(0);
    let tokens = readThemeTokens(host);
    let atlasCellW = 0;
    let atlasCellH = 0;

    let rafId = 0;
    let lastDrawNow = 0;
    let lastStepNow = 0;
    let disposed = false;
    let frameCount = 0;
    let frameSumMs = 0;
    let fpsWindowStart = performance.now();
    let fpsWindowFrames = 0;
    let lastEstimatedFps = 0;

    const rebuildAtlas = (): void => {
      if (!atlasCtx) return;
      tokens = readThemeTokens(host);
      atlasCellW = Math.max(1, Math.round(grid.cellW * dpr));
      atlasCellH = Math.max(1, Math.round(grid.cellH * dpr));
      atlasCanvas.width = atlasCellW * GLYPH_COUNT;
      atlasCanvas.height = atlasCellH * ATLAS_LEVELS;
      atlasCtx.clearRect(0, 0, atlasCanvas.width, atlasCanvas.height);
      atlasCtx.textAlign = "center";
      atlasCtx.textBaseline = "middle";
      atlasCtx.font = `500 ${Math.round(ASCII_BACKDROP_FONT_PX * dpr)}px ${tokens.fontFamily}`;

      const minAlpha = Math.min(0.85, Math.max(0.015, tokens.baseAlpha * 0.25 * effectiveIntensity));
      const maxAlpha = Math.min(0.92, Math.max(minAlpha, tokens.cursorAlpha * effectiveIntensity));

      for (let level = 0; level < ATLAS_LEVELS; level++) {
        const t = level / (ATLAS_LEVELS - 1);
        const alpha = minAlpha + (maxAlpha - minAlpha) * t;
        atlasCtx.fillStyle = `rgb(${tokens.accentRgb} / ${alpha.toFixed(4)})`;
        const centerY = level * atlasCellH + atlasCellH * 0.52;
        for (let g = 0; g < GLYPH_COUNT; g++) {
          const ch = ASCII_RAMP[g + 1]!;
          const centerX = g * atlasCellW + atlasCellW * 0.5;
          atlasCtx.fillText(ch, centerX, centerY);
        }
      }
    };

    const rebuildWordmarkMask = (): void => {
      const total = grid.cols * grid.rows;
      if (maskBuf.length !== total) {
        maskBuf = new Float32Array(total);
        moatBuf = new Float32Array(total);
        attenuationBuf = new Float32Array(total);
        jitterBuf = new Float32Array(total);
      }
      if (total === 0) return;

      for (let r = 0; r < grid.rows; r++) {
        const ny = (r + 0.5) / grid.rows;
        const rowOff = r * grid.cols;
        for (let c = 0; c < grid.cols; c++) {
          const nx = (c + 0.5) / grid.cols;
          attenuationBuf[rowOff + c] = backdropReadabilityAttenuation(nx, ny);
          const hash = ((Math.imul(c + 7919, 0x9e3779b1) ^ Math.imul(r - 104729, 0x85ebca77)) >>> 0) & 0xffff;
          jitterBuf[rowOff + c] = (hash / 65535 - 0.5) * 0.08;
        }
      }

      if (!wordmark || !maskCtx || viewW <= 0 || viewH <= 0) {
        maskBuf.fill(0);
        moatBuf.fill(0);
        return;
      }

      const box = computeWordmarkBox(viewW, viewH);
      if (!box.visible) {
        maskBuf.fill(0);
        moatBuf.fill(0);
        return;
      }

      maskCanvas.width = viewW;
      maskCanvas.height = viewH;
      maskCtx.clearRect(0, 0, viewW, viewH);
      maskCtx.fillStyle = "#ffffff";
      maskCtx.textAlign = "center";
      maskCtx.textBaseline = "middle";
      maskCtx.font = `700 ${box.fontPx}px "DM Sans", system-ui, sans-serif`;
      const spacedCtx = maskCtx as CanvasRenderingContext2D & { letterSpacing?: string };
      if ("letterSpacing" in spacedCtx) {
        spacedCtx.letterSpacing = `${Math.round(box.fontPx * 0.08)}px`;
      }
      maskCtx.fillText(wordmark, box.centerX, box.centerY);

      const image = maskCtx.getImageData(0, 0, viewW, viewH);
      downsampleAlphaMask(image.data, viewW, viewH, grid, maskBuf);
      buildWordmarkMoat(maskBuf, grid.cols, grid.rows, moatBuf);
    };

    const syncViewport = (): void => {
      const rect = host.getBoundingClientRect();
      const nextW = Math.max(0, Math.round(rect.width));
      const nextH = Math.max(0, Math.round(rect.height));
      const nextDpr = Math.min(3, Math.max(1, window.devicePixelRatio || 1));
      const sizeChanged = nextW !== viewW || nextH !== viewH;
      const dprChanged = nextDpr !== dpr;
      if (!sizeChanged && !dprChanged) return;

      viewW = nextW;
      viewH = nextH;
      dpr = nextDpr;
      grid = computeBackdropGrid(viewW, viewH);
      canvas.width = Math.max(1, Math.round(viewW * dpr));
      canvas.height = Math.max(1, Math.round(viewH * dpr));
      rebuildAtlas();
      rebuildWordmarkMask();
    };

    const renderFrame = (now: number): void => {
      const tStart = performance.now();
      const dtSec = lastStepNow > 0 ? Math.max(0, (now - lastStepNow) / 1000) : 0;
      lastStepNow = now;

      if (!isStatic && dtSec > 0) {
        stepRipples(rippleState, dtSec);
      }

      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.imageSmoothingEnabled = false;
      ctx.clearRect(0, 0, canvas.width, canvas.height);

      if (grid.cols === 0 || grid.rows === 0 || atlasCellW === 0 || atlasCellH === 0) {
        return;
      }

      const timeSec = isStatic ? 0 : now * 0.001;
      const driftX1 = seed[0] * 0.07 + timeSec * 0.16;
      const driftY1 = seed[1] * 0.07 + timeSec * 0.11;
      const driftX2 = seed[1] * 0.11 - timeSec * 0.12;
      const driftY2 = seed[0] * 0.09 + timeSec * 0.08;
      const pulse = wordmarkPulse(timeSec, isStatic);

      const hasInteractive =
        !isStatic &&
        ((rippleState.hasPointer && rippleState.cursorEnergy > 0.01) ||
          rippleState.ripples.some((r) => r.active));

      const baseScale = tokens.baseAlpha / Math.max(0.01, tokens.cursorAlpha);
      const wordScale = tokens.wordAlpha / Math.max(0.01, tokens.cursorAlpha);
      const scaleX = grid.cols > 0 ? 11 / Math.max(grid.cols, 1) : 0.1;
      const scaleY = grid.rows > 0 ? 7 / Math.max(grid.rows, 1) : 0.1;
      const rampCount = ASCII_RAMP.length;

      for (let row = 0; row < grid.rows; row++) {
        const py = grid.offsetY + (row + 0.5) * grid.cellH;
        const dy = Math.round((grid.offsetY + row * grid.cellH) * dpr);
        const rowOff = row * grid.cols;
        const n1y = row * scaleY + driftY1;
        const n2y = row * scaleY * 2.15 + driftY2;

        for (let col = 0; col < grid.cols; col++) {
          const idx = rowOff + col;
          const n1 = sampleBackdropNoise(col * scaleX + driftX1, n1y);
          const n2 = sampleBackdropNoise(col * scaleX * 2.15 + driftX2, n2y);
          const noise = n1 * 0.68 + n2 * 0.32;

          // Carve gentle open pockets so the field feels atmospheric rather than uniform.
          const pocket = Math.max(0, (noise - 0.34) / 0.66);
          const mask = maskBuf[idx]!;
          const moat = moatBuf[idx]!;
          const atten = attenuationBuf[idx]!;
          const jitter = jitterBuf[idx]!;

          let interactive = 0;
          if (hasInteractive) {
            const px = grid.offsetX + (col + 0.5) * grid.cellW;
            const sample = sampleRippleAt(rippleState, px, py);
            interactive = Math.min(1, sample.glow * 0.85 + sample.wave * 0.95);
          }

          const ambientScale = 1 - moat * 0.86;
          const ambientLevel = (pocket * 0.65 * atten + jitter) * ambientScale;
          const onWord = mask > 0.32;
          const wordBoost = onWord ? (0.56 + 0.38 * mask + 0.14 * noise) * pulse : 0;
          const glyphSignal = Math.min(1, Math.max(0, Math.max(ambientLevel, wordBoost) + interactive * 0.72));
          const glyphIndex = Math.min(rampCount - 1, Math.max(0, Math.floor(glyphSignal * rampCount)));
          if (glyphIndex === 0) continue;

          // Brightness blends between ambient base, wordmark glow, and cursor highlight.
          const brightnessRaw = Math.max(
            pocket * baseScale * atten * ambientScale,
            onWord ? (0.5 + 0.5 * mask) * wordScale * pulse : 0,
            interactive,
          );
          const levelIndex = Math.min(
            ATLAS_LEVELS - 1,
            Math.max(0, Math.round(Math.min(1, brightnessRaw) * (ATLAS_LEVELS - 1))),
          );

          const sx = (glyphIndex - 1) * atlasCellW;
          const sy = levelIndex * atlasCellH;
          const dx = Math.round((grid.offsetX + col * grid.cellW) * dpr);
          ctx.drawImage(atlasCanvas, sx, sy, atlasCellW, atlasCellH, dx, dy, atlasCellW, atlasCellH);
        }
      }

      const elapsedMs = performance.now() - tStart;
      frameCount += 1;
      frameSumMs += elapsedMs;
      fpsWindowFrames += 1;
      if (now - fpsWindowStart >= 1000) {
        lastEstimatedFps = Math.round((fpsWindowFrames * 1000) / Math.max(1, now - fpsWindowStart));
        fpsWindowStart = now;
        fpsWindowFrames = 0;
      }
      publishPerf({
        cols: grid.cols,
        rows: grid.rows,
        dpr,
        frames: frameCount,
        lastFrameMs: Number(elapsedMs.toFixed(3)),
        avgFrameMs: Number((frameSumMs / frameCount).toFixed(3)),
        estimatedFps: lastEstimatedFps,
      });
    };

    const scheduleNext = (): void => {
      if (disposed || isStatic || document.hidden) return;
      rafId = requestAnimationFrame(tick);
    };

    const tick = (now: number): void => {
      rafId = 0;
      if (disposed || isStatic || document.hidden) return;
      if (lastDrawNow === 0 || now - lastDrawNow >= TARGET_FRAME_MS) {
        lastDrawNow = now;
        renderFrame(now);
      }
      scheduleNext();
    };

    const onVisibility = (): void => {
      if (document.hidden) {
        cancelAnimationFrame(rafId);
        rafId = 0;
        lastDrawNow = 0;
        lastStepNow = 0;
      } else {
        syncViewport();
        if (isStatic) {
          renderFrame(performance.now());
        } else if (rafId === 0) {
          scheduleNext();
        }
      }
    };

    const onPointerMove = (event: PointerEvent): void => {
      if (isStatic || document.hidden) return;
      pushRipplePoint(rippleState, event.clientX, event.clientY);
    };

    const onPointerLeave = (): void => {
      rippleState.hasLastSpawn = false;
    };

    const resizeObserver = new ResizeObserver(() => {
      syncViewport();
      if (isStatic || !document.hidden) {
        renderFrame(performance.now());
      }
    });
    resizeObserver.observe(host);

    const themeObserver = new MutationObserver(() => {
      rebuildAtlas();
      if (isStatic) renderFrame(performance.now());
    });
    themeObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-interface-theme", "class"],
    });
    const shellParent = host.parentElement;
    if (shellParent && shellParent !== document.documentElement) {
      themeObserver.observe(shellParent, {
        attributes: true,
        attributeFilter: ["data-interface-theme", "class"],
      });
    }

    let fontsActive = true;
    void document.fonts?.ready.then(() => {
      if (!fontsActive || disposed) return;
      rebuildAtlas();
      rebuildWordmarkMask();
      renderFrame(performance.now());
    });

    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    document.addEventListener("pointerleave", onPointerLeave);
    window.addEventListener("blur", onPointerLeave);

    syncViewport();
    renderFrame(performance.now());
    if (!isStatic && !document.hidden) {
      scheduleNext();
    }

    return () => {
      disposed = true;
      fontsActive = false;
      cancelAnimationFrame(rafId);
      resizeObserver.disconnect();
      themeObserver.disconnect();
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("pointermove", onPointerMove);
      document.removeEventListener("pointerleave", onPointerLeave);
      window.removeEventListener("blur", onPointerLeave);
    };
  }, [isEnabled, isStatic, effectiveIntensity, wordmark]);

  if (!isEnabled) return null;

  return (
    <div
      ref={hostRef}
      className={className ? `gp-ascii-backdrop ${className}` : "gp-ascii-backdrop"}
      aria-hidden="true"
    >
      <canvas ref={canvasRef} className="gp-ascii-backdrop-canvas" />
    </div>
  );
});
