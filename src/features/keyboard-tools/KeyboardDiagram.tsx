import type { ReactNode } from "react";
import { useHubT } from "../../hub/i18n";
import { legend, type Layout } from "./layout";

export function KeyboardDiagram({ layout, held, tested, chatter }: {
  layout: Layout;
  held: ReadonlyMap<string, string>;
  tested: ReadonlySet<string>;
  chatter: ReadonlyMap<string, unknown>;
}): ReactNode {
  const kt = useHubT().keyboardTools;
  const cells = layout.cells;
  const left = Math.min(...cells.map(k=>k.x),0);
  const top = Math.min(...cells.map(k=>k.y));
  const width = Math.max(1,...cells.map(k=>k.x + k.w - left));
  const height = Math.max(1,...cells.map(k=>k.y + k.h - top));
  const classes = (code: string): string => [
    "kt-keycap", held.has(code) && "is-held", tested.has(code) && "is-tested", chatter.has(code) && "is-chatter",
  ].filter(Boolean).join(" ");
  return (
    <div className="kt-matrix" role="img" aria-label={kt.testerTitle}>
      {cells.length > 0 && (
        <div className="kt-board" style={{ aspectRatio: String(width / height), maxWidth: (width * 47) + "px" }}>
          {cells.map((cell,index) => (
            <span key={index} className={classes(cell.code)} title={cell.label ?? cell.code}
              data-code={cell.code}
              style={{
                left: (cell.x-left)*100/width+"%", top: (cell.y-top)*100/height+"%",
                width: cell.w*100/width+"%", height: cell.h*100/height+"%",
                transform: cell.rotation ? "rotate("+cell.rotation+"deg)" : undefined,
                transformOrigin: cell.rotation ? ((cell.rx ?? 0)-cell.x)*100/cell.w+"% "+((cell.ry ?? 0)-cell.y)*100/cell.h+"%" : undefined,
              }}>
              <span className={cell.code==="Enter" && cell.h===2 && cell.w===1.5 ? "kt-iso-enter" : undefined}>
                {cell.label ?? legend(cell.code)}
              </span>
            </span>
          ))}
        </div>
      )}
      {layout.extras.length > 0 && (
        <div className="kt-extra-keys">
          <span>{kt.extraKeys}</span>
          {layout.extras.map(code => <span key={code} className={classes(code)}><span>{legend(code)}</span></span>)}
        </div>
      )}
    </div>
  );
}
