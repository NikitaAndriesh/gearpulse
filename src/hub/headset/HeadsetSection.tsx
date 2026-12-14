import { ChevronDown, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

export type HeadsetSectionId = "eq" | "mic" | "power" | "lighting" | "advanced";

const SECTION_STORAGE_KEY = "gear.headset.sections.v1";

const DEFAULT_SECTIONS: Record<HeadsetSectionId, boolean> = {
  eq: false,
  mic: false,
  power: false,
  lighting: false,
  advanced: false,
};

export function readHeadsetSectionsState(): Record<HeadsetSectionId, boolean> {
  try {
    const saved = localStorage.getItem(SECTION_STORAGE_KEY);
    if (!saved) return { ...DEFAULT_SECTIONS };
    const raw: unknown = JSON.parse(saved);
    if (typeof raw !== "object" || raw === null) return { ...DEFAULT_SECTIONS };
    const record = raw as Record<string, unknown>;
    return {
      eq: record.eq === true,
      mic: record.mic === true,
      power: record.power === true,
      lighting: record.lighting === true,
      advanced: record.advanced === true,
    };
  } catch {
    return { ...DEFAULT_SECTIONS };
  }
}

export function writeHeadsetSectionsState(state: Record<HeadsetSectionId, boolean>): void {
  try {
    localStorage.setItem(SECTION_STORAGE_KEY, JSON.stringify(state));
  } catch {
    // Ignore storage quota or private-mode failures.
  }
}

export function HeadsetSection({
  id,
  icon: Icon,
  title,
  summary,
  badge,
  open,
  onToggle,
  children,
}: {
  id: HeadsetSectionId;
  icon?: LucideIcon;
  title: string;
  summary: string;
  badge?: ReactNode;
  open: boolean;
  onToggle: (id: HeadsetSectionId, isOpen: boolean) => void;
  children: ReactNode;
}): ReactNode {
  return (
    <details
      className="hs-section"
      data-section={id}
      open={open}
      onToggle={(event) => onToggle(id, event.currentTarget.open)}
    >
      <summary className="hs-section-head">
        <span className="hs-section-title">
          {Icon ? <Icon size={13} strokeWidth={1.9} aria-hidden="true" /> : null}
          {title}
        </span>
        {badge}
        <span className="hs-section-summary" title={summary}>
          {summary}
        </span>
        <ChevronDown size={14} className="hs-section-chevron" aria-hidden="true" />
      </summary>
      <div className="hs-section-body">{children}</div>
    </details>
  );
}
