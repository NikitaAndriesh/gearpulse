import type { ReactNode } from "react";
import { formatEqFrequency, formatSignedDb } from "../headsetSoundPresets";

interface Point {
  x: number;
  y: number;
  hz: number;
  gain: number;
}

function buildSmoothPath(points: readonly Point[]): string {
  if (points.length === 0) return "";
  if (points.length === 1) return `M ${points[0]!.x} ${points[0]!.y}`;
  let d = `M ${points[0]!.x.toFixed(1)} ${points[0]!.y.toFixed(1)}`;
  for (let i = 0; i < points.length - 1; i++) {
    const p0 = points[Math.max(0, i - 1)]!;
    const p1 = points[i]!;
    const p2 = points[i + 1]!;
    const p3 = points[Math.min(points.length - 1, i + 2)]!;
    const cp1x = p1.x + (p2.x - p0.x) / 6;
    const cp1y = p1.y + (p2.y - p0.y) / 6;
    const cp2x = p2.x - (p3.x - p1.x) / 6;
    const cp2y = p2.y - (p3.y - p1.y) / 6;
    d += ` C ${cp1x.toFixed(1)} ${cp1y.toFixed(1)}, ${cp2x.toFixed(1)} ${cp2y.toFixed(1)}, ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
  }
  return d;
}

export function EqCurvePreview({
  gains,
  frequencies,
  limit,
  ru,
}: {
  gains: readonly number[];
  frequencies: readonly number[];
  limit: number;
  ru: boolean;
}): ReactNode {
  if (gains.length === 0 || limit <= 0) return null;

  const width = 560;
  const height = 74;
  const padX = 28;
  const padTop = 10;
  const padBottom = 18;
  const innerW = width - padX * 2;
  const innerH = height - padTop - padBottom;
  const midY = padTop + innerH / 2;

  const points: Point[] = gains.map((gain, index) => {
    const t = gains.length === 1 ? 0.5 : index / (gains.length - 1);
    const clamped = Math.max(-limit, Math.min(limit, gain));
    return {
      x: padX + t * innerW,
      y: midY - (clamped / limit) * (innerH / 2),
      hz: frequencies[index] ?? 0,
      gain: clamped,
    };
  });

  const linePath = buildSmoothPath(points);
  const first = points[0]!;
  const last = points[points.length - 1]!;
  const areaPath = `${linePath} L ${last.x.toFixed(1)} ${midY.toFixed(1)} L ${first.x.toFixed(1)} ${midY.toFixed(1)} Z`;

  return (
    <div className="hs-eq-curve" aria-hidden="true">
      <svg viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none" className="hs-eq-curve-svg">
        <line x1={padX} y1={padTop} x2={width - padX} y2={padTop} className="hs-eq-grid" />
        <line x1={padX} y1={midY} x2={width - padX} y2={midY} className="hs-eq-zero" />
        <line x1={padX} y1={padTop + innerH} x2={width - padX} y2={padTop + innerH} className="hs-eq-grid" />

        <text x={4} y={padTop + 4} className="hs-eq-axis">{`+${limit}`}</text>
        <text x={8} y={midY + 3} className="hs-eq-axis">0</text>
        <text x={4} y={padTop + innerH + 3} className="hs-eq-axis">{`-${limit}`}</text>

        <path d={areaPath} className="hs-eq-area" />
        <path d={linePath} className="hs-eq-line" />

        {points.map((pt, index) => (
          <g key={index}>
            <circle cx={pt.x} cy={pt.y} r={3.2} className="hs-eq-dot">
              <title>{`${formatEqFrequency(pt.hz, ru)}: ${formatSignedDb(pt.gain)} dB`}</title>
            </circle>
            {pt.hz > 0 && (
              <text x={pt.x} y={height - 3} textAnchor="middle" className="hs-eq-freq">
                {formatEqFrequency(pt.hz, ru)}
              </text>
            )}
          </g>
        ))}
      </svg>
    </div>
  );
}
