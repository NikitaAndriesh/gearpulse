import { memo, type ReactNode } from "react";
import { AsciiBackdrop } from "./AsciiBackdrop";

/** Backwards-compatible alias delegating to the full-window `<AsciiBackdrop />`. */
export const AsciiField = memo(function AsciiField({
  reducedMotion,
}: {
  theme?: string;
  reducedMotion: boolean;
}): ReactNode {
  return <AsciiBackdrop reducedMotion={reducedMotion} />;
});
