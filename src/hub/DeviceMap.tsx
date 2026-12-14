import { useState, type ReactNode } from "react";
import { deviceLayout, type Control } from "./deviceLayouts";
import { useHubLocale } from "./i18n";
import type { UnifiedWirelessDevice } from "./types";

export interface MapSelection {
  controls?: Control[];
  active: number;
  choose: (point: Control) => void;
}

export function DeviceMap({ device, selection, fallback }: {
  device: UnifiedWirelessDevice; selection: MapSelection; fallback: ReactNode;
}): ReactNode {
  const lang = useHubLocale() === "ru" ? 1 : 0;
  const [hover, setHover] = useState<number>();
  const views = deviceLayout(device)?.views;
  const view = views?.find(v => v.points.some(p => p.id === selection.active)) ?? views?.[0];
  if (!views || !view) {
    const controls = selection.controls ?? [];
    const active = hover ?? selection.active;
    const count = Math.ceil(controls.length / 2);
    // Side rails group functions without suggesting a physical location on an uncalibrated photo.
    const rail = (start: number, end: number): ReactNode => (
      <div className="feature-rail">
        {controls.slice(start, end).map((point, index) => (
          <button key={point.id} type="button" className={active === point.id ? "lit" : ""}
            aria-pressed={selection.active === point.id} onClick={() => selection.choose(point)}
            onPointerEnter={() => setHover(point.id)} onPointerLeave={() => setHover(undefined)}
            onFocus={() => setHover(point.id)} onBlur={() => setHover(undefined)}>
            <b>{start + index + 1}</b>
            <span>{point.title[lang]}</span>
          </button>
        ))}
      </div>
    );
    return <div className="device-map generated-map" role="group" aria-label={lang ? "Карта функций" : "Feature map"}>
      <strong>{lang ? "Карта функций" : "Feature map"}</strong>
      <div className="feature-stage">
        {rail(0, count)}
        {fallback}
        {rail(count, controls.length)}
      </div>
    </div>;
  }
  const points = views.flatMap(v => v.points);
  const active = view.points.find(p => p.id === hover) ?? view.points.find(p => p.id === selection.active);
  return <div className="device-map">
    <div className="angle-bar">{views.map(v => views.length > 1
      ? <button key={v.image} className={"hub-choice" + (view === v ? " is-active" : "")}
          aria-pressed={view === v} onClick={() => { if (v.points[0]) selection.choose(v.points[0]); }}>{v.title[lang]}</button>
      : <strong key={v.image}>{v.title[lang]}</strong>)}</div>
    <div className="map-image" key={view.image}>
      <img src={"/devices/" + view.image + ".png"} alt={device.model} draggable={false}/>
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
        {view.points.map(({id, xy:[x,y,a,b]}) => <g key={id} className={id === active?.id ? "lit" : ""}>
          <path d={`M${x} ${y} L${a} ${b}`} vectorEffect="non-scaling-stroke"/>
          <circle cx={x} cy={y} r="1.1" />
        </g>)}
      </svg>
      {view.points.map(p => <button key={p.id} className={"map-pin" + (active === p ? " lit" : "")}
        style={{left:p.xy[2]+"%",top:p.xy[3]+"%"}} aria-label={p.title[lang]}
        aria-pressed={p.id === selection.active} title={p.title[lang]}
        onPointerEnter={() => setHover(p.id)} onPointerLeave={() => setHover(undefined)}
        onFocus={() => setHover(p.id)} onBlur={() => setHover(undefined)}
        onClick={() => { setHover(undefined); selection.choose(p); }}>{points.indexOf(p)+1}</button>)}
    </div>
    <div className="map-caption" aria-live="polite">
      <strong>{active?.title[lang]}</strong>
      {active?.hint && <span>{active.hint[lang]}</span>}
    </div>
  </div>;
}
