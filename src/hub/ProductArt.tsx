import { useEffect, useId, useState, type ReactNode } from "react";
import { ImagePlus, RotateCcw } from "lucide-react";
import { customPhoto, photoKey, productPhoto } from "./productPhotos";
import { useHubLocale } from "./i18n";
import type { UnifiedWirelessDevice } from "./types";

/** Unbranded silhouettes for products without a verified photograph. */
function Diagram({kind}: {kind: string}): ReactNode {
  const id = "body" + useId().replace(/[^a-zA-Z0-9]/g, "");
  const body = "url(#" + id + ")";
  return <svg className="product-diagram" viewBox="0 0 400 300" aria-hidden="true">
    <defs>
      <linearGradient id={id} x2="0.8" y2="1">
        <stop stopColor="#74797f"/><stop offset=".46" stopColor="#393e45"/><stop offset="1" stopColor="#16191e"/>
      </linearGradient>
    </defs>
    <g fill={body} stroke="#838b94" strokeWidth="1.4" strokeLinejoin="round">
      {kind === "mouse" ? <g transform="rotate(18 200 150)">
        <path d="M200 17C142 17 124 45 124 134C124 206 110 277 200 282C290 277 276 206 276 134C276 45 258 17 200 17Z"/>
        <path d="M124 124 Q200 143 276 124 M200 17V133" fill="none" stroke="#151820" strokeWidth="3"/>
        <rect x="188" y="45" width="24" height="63" rx="12" fill="#11151b"/>
        <rect x="192" y="50" width="16" height="51" rx="8"/>
        <path d="M186 238 Q200 245 214 238" fill="none" stroke="var(--accent)" strokeWidth="3"/>
      </g> : kind === "headset" ? <>
        <path d="M80 185V142C80 -9 320 -9 320 142V185H295V145C295 24 105 24 105 145V185Z"/>
        {[0,1].map(i => <g key={i} transform={i ? "translate(400 0) scale(-1 1)" : undefined}>
          <rect x="60" y="143" width="72" height="106" rx="33"/>
          <rect x="103" y="134" width="35" height="125" rx="17" fill="#1b1f26"/>
          <circle cx="83" cy="193" r="11" fill="#101318" stroke="var(--accent)"/>
        </g>)}
      </> : kind === "keyboard" ? <g transform="rotate(-8 200 150)">
        <rect x="8" y="81" width="384" height="146" rx="16"/>
        {Array.from({length: 5}, (_, row) => <g key={row}>
          {Array.from({length: 15}, (_, col) => row === 4 && col > 3 && col < 10 ? null :
            <rect key={col} x={21 + col*24} y={95 + row*24} width={row === 4 && col === 3 ? 164 : 20}
              height="20" rx="4" fill={row + col === 0 ? "var(--accent)" : "#252932"}/>)}
        </g>)}
      </g> : kind === "controller" ? <>
        <path d="M97 65Q121 54 158 70H242Q279 54 303 65C350 77 387 241 338 245Q318 250 270 190H130Q82 250 62 245C13 241 50 77 97 65Z"/>
        <path d="M99 94H114V109H129V124H114V139H99V124H84V109H99Z" fill="#11151b"/>
        <circle cx="158" cy="156" r="20"/><circle cx="242" cy="156" r="20"/>
        {[[291,97],[272,116],[310,116],[291,135]].map(([x,y]) => <circle key={x+"-"+y} cx={x} cy={y} r="8" fill="#11151b" stroke="var(--accent)"/>)}
      </> : <>
        <rect x="120" y="45" width="160" height="210" rx="42"/>
        <circle cx="200" cy="150" r="42"/><circle cx="200" cy="150" r="14" fill="var(--accent)"/>
      </>}
    </g>
  </svg>;
}

const KEYBOARD_PHOTOS = new Set([
  "logitech-g915-x-tkl.png",
  "wallhack-k-001.png",
  "keychron-g6-he.png",
  "unknown-keyboard.png",
  // Wikimedia Commons cut-outs, credited in public/devices/ATTRIBUTION.md.
  "apple-magic-keyboard.png",
  "keychron-k4.png",
  "logitech-g512.png",
  "logitech-k380.png",
  "logitech-mx-keys.png",
  "microsoft-natural-ergonomic-keyboard.png",
]);

const CONTROLLER_PHOTOS = new Set([
  "gamepads/manba-one.png",
  "gamepads/dualsense.png",
  "gamepads/dualsense-edge.png",
  "gamepads/dualshock-4.png",
  "gamepads/xbox-series.png",
  "gamepads/xbox-elite-2.png",
  "gamepads/switch-pro.png",
  "gamepads/xbox-360.png",
  "gamepads/logitech-f310.png",
  "gamepads/8bitdo-ultimate-2.png",
  "gamepads/steam-deck.png",
  "gamepads/generic-gamepad.png",
]);

function scopedProductPhoto(device: UnifiedWirelessDevice): string | undefined {
  const candidate = productPhoto(device);
  if (!candidate) return undefined;
  const kind = device.kind.toLowerCase();
  if (kind === "mouse" || kind === "headset") return candidate;
  if (kind === "controller") {
    return CONTROLLER_PHOTOS.has(candidate) ? candidate : undefined;
  }
  if (candidate.startsWith("catalog/")) return candidate;
  if (kind === "keyboard" && KEYBOARD_PHOTOS.has(candidate)) return candidate;
  return undefined;
}

export function ProductArt({device, editable = false}: {device: UnifiedWirelessDevice; editable?: boolean}): ReactNode {
  const key = photoKey(device);
  const bundled = scopedProductPhoto(device);
  const ru = useHubLocale() === "ru";
  const [custom, setCustom] = useState<string>();
  const [failed, setFailed] = useState<string>();
  const [error, setError] = useState(false);
  useEffect(() => {
    let closed = false;
    let url: string | undefined;
    const load = async (): Promise<void> => {
      const blob = await customPhoto(key).catch(() => undefined);
      if (closed) return;
      if (url) URL.revokeObjectURL(url);
      url = blob && URL.createObjectURL(blob);
      setCustom(url);
    };
    void load();
    window.addEventListener("photo:" + key, load);
    return () => {
      closed = true;
      window.removeEventListener("photo:" + key, load);
      if (url) URL.revokeObjectURL(url);
    };
  }, [key]);
  const save = async (file: File | null): Promise<void> => {
    try {
      if (file) {
        if (!["image/jpeg","image/png","image/webp"].includes(file.type) || file.size > 8 * 1024 * 1024) throw new Error();
        const url = URL.createObjectURL(file);
        try {
          const image = new Image();
          image.src = url;
          await image.decode();
        } finally { URL.revokeObjectURL(url); }
      }
      await customPhoto(key, file);
      setError(false);
      window.dispatchEvent(new Event("photo:" + key));
    } catch { setError(true); }
  };
  const src = custom ?? (bundled ? "/devices/" + bundled : undefined);
  const label = ru ? "Выбрать фото модели" : "Choose a model photo";
  const reset = ru ? "Вернуть исходное изображение" : "Restore original artwork";
  return <>
    <span className={`gear-photo is-${device.kind}${!custom && bundled === "logitech-mx-master-3s.png" ? " cutout" : ""}`} aria-hidden="true">
      {src && failed !== src ? <img src={src} alt="" draggable={false} onError={() => setFailed(src)}/> : <Diagram kind={device.kind}/>}
    </span>
    {editable && <div className="photo-tools">
      <label title={label}><ImagePlus size={15}/><input type="file" aria-label={label} accept="image/jpeg,image/png,image/webp"
        onChange={e => {const file = e.currentTarget.files?.[0]; e.currentTarget.value = ""; if (file) void save(file);}}/></label>
      {custom && <button type="button" title={reset} aria-label={reset} onClick={() => void save(null)}><RotateCcw size={14}/></button>}
      {error && <span role="alert">{ru ? "Не удалось сохранить фото. PNG, JPG или WebP до 8 МБ." : "Cannot save photo. Use PNG, JPG or WebP up to 8 MB."}</span>}
    </div>}
  </>;
}
