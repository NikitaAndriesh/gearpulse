import { useEffect, useRef, type MouseEvent, type ReactNode } from "react";
import type { AbMode } from "./previewEngine";

interface VoiceWaveformProps {
  readonly originalPeaks: readonly number[];
  readonly processedPeaks: readonly number[];
  readonly livePeaks: readonly number[];
  readonly recording: boolean;
  readonly playing: boolean;
  readonly playheadRatio: number;
  readonly abMode: AbMode;
  readonly gateDb: number;
  readonly isClipping: boolean;
  readonly emptyText: string;
  readonly ariaLabel: string;
  readonly originalLabel: string;
  readonly processedLabel: string;
  readonly durationSec: number | null;
  readonly onSeek?: (ratio: number) => void;
}

function drawEnvelope(
  ctx: CanvasRenderingContext2D,
  peaks: readonly number[],
  w: number,
  h: number,
  fill: string,
  stroke: string,
  lineWidth = 1.25,
): void {
  if (peaks.length === 0) return;
  const mid = h * 0.5;
  const maxHalf = Math.max(4, h * 0.44);
  const count = peaks.length;

  ctx.beginPath();
  for (let i = 0; i < count; i++) {
    const x = count === 1 ? w * 0.5 : (i / (count - 1)) * w;
    const amp = Math.max(0.02, Math.min(1, peaks[i] ?? 0)) * maxHalf;
    if (i === 0) ctx.moveTo(x, mid - amp);
    else ctx.lineTo(x, mid - amp);
  }
  for (let i = count - 1; i >= 0; i--) {
    const x = count === 1 ? w * 0.5 : (i / (count - 1)) * w;
    const amp = Math.max(0.02, Math.min(1, peaks[i] ?? 0)) * maxHalf;
    ctx.lineTo(x, mid + amp);
  }
  ctx.closePath();
  ctx.fillStyle = fill;
  ctx.fill();

  ctx.beginPath();
  for (let i = 0; i < count; i++) {
    const x = count === 1 ? w * 0.5 : (i / (count - 1)) * w;
    const amp = Math.max(0.02, Math.min(1, peaks[i] ?? 0)) * maxHalf;
    if (i === 0) ctx.moveTo(x, mid - amp);
    else ctx.lineTo(x, mid - amp);
  }
  ctx.strokeStyle = stroke;
  ctx.lineWidth = lineWidth;
  ctx.stroke();

  ctx.beginPath();
  for (let i = 0; i < count; i++) {
    const x = count === 1 ? w * 0.5 : (i / (count - 1)) * w;
    const amp = Math.max(0.02, Math.min(1, peaks[i] ?? 0)) * maxHalf;
    if (i === 0) ctx.moveTo(x, mid + amp);
    else ctx.lineTo(x, mid + amp);
  }
  ctx.stroke();
}

export function VoiceWaveform({
  originalPeaks,
  processedPeaks,
  livePeaks,
  recording,
  playing,
  playheadRatio,
  abMode,
  gateDb,
  isClipping,
  emptyText,
  ariaLabel,
  originalLabel,
  processedLabel,
  durationSec,
  onSeek,
}: VoiceWaveformProps): ReactNode {
  const hostRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const hasClip = originalPeaks.length > 0;

  useEffect(() => {
    const canvas = canvasRef.current;
    const host = hostRef.current;
    if (!canvas || !host) return;

    const paint = (): void => {
      const rect = host.getBoundingClientRect();
      const w = Math.max(120, Math.floor(rect.width));
      const h = Math.max(40, Math.floor(rect.height));
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
        canvas.width = Math.floor(w * dpr);
        canvas.height = Math.floor(h * dpr);
      }

      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.save();
      ctx.scale(dpr, dpr);
      ctx.clearRect(0, 0, w, h);

      const styles = getComputedStyle(host);
      const accent = styles.getPropertyValue("--accent").trim() || "#5dde89";
      const text3 = styles.getPropertyValue("--text-3").trim() || "#7f858d";
      const bad = styles.getPropertyValue("--bad").trim() || "#ff6b6b";
      const warn = styles.getPropertyValue("--warn").trim() || "#f2b84b";
      const line2 = styles.getPropertyValue("--line-2").trim() || "rgba(255,255,255,0.12)";

      const mid = h * 0.5;
      ctx.strokeStyle = line2;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(0, mid);
      ctx.lineTo(w, mid);
      ctx.stroke();

      if (recording) {
        const bars = livePeaks.length;
        const barSlot = w / Math.max(60, bars);
        const maxHalf = h * 0.44;
        for (let i = 0; i < bars; i++) {
          const p = Math.max(0.04, Math.min(1, livePeaks[i] ?? 0));
          const x = i * barSlot + 1;
          const bh = Math.max(3, p * maxHalf * 2);
          ctx.fillStyle = p >= 0.96 ? bad : accent;
          ctx.fillRect(x, mid - bh * 0.5, Math.max(1.5, barSlot - 2), bh);
        }
        ctx.restore();
        return;
      }

      if (!hasClip) {
        ctx.restore();
        return;
      }

      // Draw original silhouette underneath.
      ctx.save();
      ctx.globalAlpha = abMode === "original" ? 0.55 : 0.28;
      drawEnvelope(ctx, originalPeaks, w, h, text3, text3, abMode === "original" ? 1.5 : 1);
      ctx.restore();

      // Draw processed overlay in emerald accent.
      if (processedPeaks.length > 0) {
        ctx.save();
        ctx.globalAlpha = abMode === "processed" ? 0.32 : 0.14;
        drawEnvelope(ctx, processedPeaks, w, h, accent, "transparent", 0);
        ctx.globalAlpha = abMode === "processed" ? 0.96 : 0.42;
        drawEnvelope(ctx, processedPeaks, w, h, "transparent", accent, abMode === "processed" ? 1.5 : 1);
        ctx.restore();
      }

      // Draw gate threshold guide line when gate is active.
      if (gateDb > -80) {
        const gateAmp = Math.min(0.95, 10 ** (gateDb / 20));
        const offset = Math.max(2, gateAmp * h * 0.44);
        ctx.save();
        ctx.setLineDash([3, 4]);
        ctx.strokeStyle = warn;
        ctx.globalAlpha = 0.42;
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(0, mid - offset);
        ctx.lineTo(w, mid - offset);
        ctx.moveTo(0, mid + offset);
        ctx.lineTo(w, mid + offset);
        ctx.stroke();
        ctx.restore();
      }

      // Highlight original peaks near clipping.
      if (isClipping) {
        ctx.save();
        ctx.fillStyle = bad;
        ctx.globalAlpha = 0.75;
        const count = originalPeaks.length;
        for (let i = 0; i < count; i++) {
          if ((originalPeaks[i] ?? 0) >= 0.96) {
            const x = count === 1 ? w * 0.5 : (i / (count - 1)) * w;
            ctx.fillRect(x - 1, 2, 2, 4);
          }
        }
        ctx.restore();
      }

      // Playhead cursor.
      if (playing || playheadRatio > 0) {
        const px = Math.max(1, Math.min(w - 1, playheadRatio * w));
        ctx.save();
        ctx.strokeStyle = "#ffffff";
        ctx.globalAlpha = 0.88;
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.moveTo(px, 2);
        ctx.lineTo(px, h - 2);
        ctx.stroke();
        ctx.restore();
      }

      ctx.restore();
    };

    paint();
    const observer = new ResizeObserver(paint);
    observer.observe(host);
    return () => observer.disconnect();
  }, [
    originalPeaks,
    processedPeaks,
    livePeaks,
    recording,
    playing,
    playheadRatio,
    abMode,
    gateDb,
    isClipping,
    hasClip,
  ]);

  const handleClick = (event: MouseEvent<HTMLDivElement>): void => {
    if (!hasClip || recording || !onSeek || !hostRef.current) return;
    const rect = hostRef.current.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
    onSeek(ratio);
  };

  return (
    <div
      ref={hostRef}
      className={`vl-wave-box${hasClip && !recording ? " is-interactive" : ""}${recording ? " is-recording" : ""}`}
      role={hasClip && !recording ? "slider" : "img"}
      aria-label={ariaLabel}
      aria-valuemin={hasClip && !recording ? 0 : undefined}
      aria-valuemax={hasClip && !recording ? 100 : undefined}
      aria-valuenow={hasClip && !recording ? Math.round(playheadRatio * 100) : undefined}
      onClick={handleClick}
    >
      <canvas ref={canvasRef} className="vl-wave-canvas" />
      {!hasClip && !recording && <span className="vl-wave-empty">{emptyText}</span>}
      {hasClip && !recording && (
        <div className="vl-wave-badges">
          <span className={`vl-wave-tag is-orig${abMode === "original" ? " is-on" : ""}`}>
            <i />
            {originalLabel}
          </span>
          <span className={`vl-wave-tag is-proc${abMode === "processed" ? " is-on" : ""}`}>
            <i />
            {processedLabel}
          </span>
          {durationSec !== null && (
            <span className="vl-wave-time">{durationSec.toFixed(1)}s</span>
          )}
        </div>
      )}
    </div>
  );
}
