import type { ReactNode } from "react";

/**
 * GearPulse brand mark consistent with `TitleBar.tsx`'s `.hub-titlebar-mark`.
 */
export function AppIconMark({ size = 28 }: { size?: number }): ReactNode {
  const iconSize = Math.round(size * 0.56);
  return (
    <span
      className="om-app-mark"
      style={{ width: `${size}px`, height: `${size}px` }}
      aria-hidden="true"
    >
      <svg
        width={iconSize}
        height={iconSize}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="2.3"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        <path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2" />
      </svg>
    </span>
  );
}
