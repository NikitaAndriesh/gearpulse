import { describeViaKeycode, viaActiveKeys, viaEventCodeFromKeycode } from "@openmouse/keyboard-protocol/via";
import type { KeyboardWorkspace } from "../../device/keyboard-workspace.ts";
import { COMMON_VK_OPTIONS, normalizeVidPid, vkFromBrowserCode } from "./serialization.ts";

export const sizes = ["full", "tkl", "75", "65", "60"] as const;
type Size = typeof sizes[number];
export interface Preset { size: Size; iso: boolean }
export interface LayoutState { seen: string[]; choice?: Preset; learned?: true }
export interface Cell {
  code: string;
  label?: string;
  x: number;
  y: number;
  w: number;
  h: number;
  rotation?: number;
  rx?: number;
  ry?: number;
}
interface Report extends Preset {
  source: "vial" | "via" | "driver";
  cells: readonly Cell[];
}
export interface Hints { report?: Report; model?: string; usages?: number[] }
export interface Layout extends Preset {
  source: Report["source"] | "model" | "descriptor" | "guess" | "typing" | "choice" | "learned";
  cells: readonly Cell[];
  extras: string[];
}

const legends: Record<string,string> = {
  Backspace: "⌫", CapsLock: "Caps", PrintScreen: "Prt", ScrollLock: "Scr", Pause: "Pau",
  ArrowUp: "↑", ArrowLeft: "←", ArrowRight: "→", ArrowDown: "↓", PageUp: "Pg↑", PageDown: "Pg↓",
  ControlRight: "Ctrl", ControlLeft: "Ctrl", ShiftLeft: "Shift", ShiftRight: "Shift",
  AltLeft: "Alt", AltRight: "Alt", MetaLeft: "Win", MetaRight: "Win", ContextMenu: "☰",
  Delete: "Del", Insert: "Ins", NumLock: "Num", NumpadEnter: "↵",
};

export function legend(code: string): string {
  return legends[code] ?? vkFromBrowserCode(code)?.label.replace(/^Num /, "") ?? code;
}

// WM_INPUT supplies generic modifiers and reuses the navigation VKs with Num Lock off.
export function physicalCode(vk: number, scan: number, extended: boolean): string {
  if (vk === 16) return scan === 54 ? "ShiftRight" : "ShiftLeft";
  if (vk === 17) return extended ? "ControlRight" : "ControlLeft";
  if (vk === 18) return extended ? "AltRight" : "AltLeft";
  if (vk === 13 && extended) return "NumpadEnter";
  if (!extended && scan >= 71 && scan <= 83) {
    const pad = ["7","8","9","Subtract","4","5","6","Add","1","2","3","0","Decimal"][scan-71];
    if (pad) return "Numpad" + pad;
  }
  if (scan === 86) return "IntlBackslash";
  return COMMON_VK_OPTIONS.find(item => item.vk === vk)?.browserCode ?? "VK" + vk.toString(16).toUpperCase();
}

export function presetKeys({size, iso}: Preset): Cell[] {
  const cells: Cell[] = [];
  const compact = size === "65" || size === "75";
  const wide = size === "tkl" || size === "full";
  const put = (code: string, x: number, y: number, w=1, h=1): void => {
    cells.push({code,x,y,w,h});
  };
  const row = (y: number, ...items: (string | [string,number])[]): void => {
    let x = 0;
    for (const item of items) {
      const [code,w] = typeof item === "string" ? [item,1] as const : item;
      put(code,x,y,w);
      x += w;
    }
  };
  const letters = (line: string): string[] => [...line].map(ch => "Key" + ch);
  if (wide || size === "75") {
    put("Escape",0,0);
    for (let i=0; i<12; i++) put("F"+(i+1),wide ? 2+i+Math.floor(i/4)*0.5 : 1.5+i,0);
    if (wide) ["PrintScreen","ScrollLock","Pause"].forEach((key,i)=>put(key,15.5+i,0));
    else put("PrintScreen",15,0);
  }
  row(1.3, wide || size === "75" ? "Backquote" : "Escape", ...[..."1234567890"].map(d=>"Digit"+d),
    "Minus","Equal",["Backspace",2]);
  row(2.3, ["Tab",1.5],...letters("QWERTYUIOP"),"BracketLeft","BracketRight");
  row(3.3, ["CapsLock",1.75],...letters("ASDFGHJKL"),"Semicolon","Quote");
  put("Backslash",iso?12.75:13.5,iso?3.3:2.3,iso?1:1.5);
  if (iso) put("Enter",13.5,2.3,1.5,2);
  else put("Enter",12.75,3.3,2.25);
  row(4.3, ["ShiftLeft",iso?1.25:2.25],...(iso?["IntlBackslash"]:[]),
    ...letters("ZXCVBNM"),"Comma","Period","Slash",["ShiftRight",compact?1.75:2.75]);
  row(5.3, ["ControlLeft",1.25],["MetaLeft",1.25],["AltLeft",1.25],["Space",6.25]);
  if (compact) {
    ["AltRight","ContextMenu","ControlRight"].forEach((key,i)=>put(key,10+i,5.3));
    ["Delete","PageUp","PageDown","End"].forEach((key,i)=>put(key,15,1.3+i));
  } else {
    ["AltRight","MetaRight","ContextMenu","ControlRight"].forEach((key,i)=>put(key,10+i*1.25,5.3,1.25));
  }
  if (size !== "60") {
    const x = compact ? 13 : 15.5;
    put("ArrowUp",x+1,4.3);
    ["ArrowLeft","ArrowDown","ArrowRight"].forEach((key,i)=>put(key,x+i,5.3));
  }
  if (wide) ["Insert","Home","PageUp","Delete","End","PageDown"].forEach((key,i)=>put(key,15.5+i%3,1.3+Math.floor(i/3)));
  if (size === "full") {
    ["NumLock","NumpadDivide","NumpadMultiply","NumpadSubtract"].forEach((key,i)=>put(key,19+i,1.3));
    [..."789456123"].forEach((n,i)=>put("Numpad"+n,19+i%3,2.3+Math.floor(i/3)));
    put("NumpadAdd",22,2.3,1,2);
    put("NumpadEnter",22,4.3,1,2);
    put("Numpad0",19,5.3,2);
    put("NumpadDecimal",21,5.3);
  }
  return cells;
}

function modelSize(name: string): Size | undefined {
  if (/TKL|tenkeyless|A87\b|Huntsman.*Tournament|Wooting (One|80HE)|Keychron (?:Q3|V3|K8)\b/i.test(name)) return "tkl";
  if (/Keychron (?:Q1|V1|K2|K3)\b|75%|EDGE75|ATK RS7/i.test(name)) return "75";
  if (/65%|ATK68|MAD68|Keychron (?:Q2|V2|K6)\b|BlackWidow V3 Mini/i.test(name)) return "65";
  if (/60%|60HE|63HE|ATK60|ATK RS6|PRO X 60|Huntsman Mini|Keychron (?:Q4|V4|K12)\b/i.test(name)) return "60";
  if (/full.size|Wooting Two|Keychron (?:Q6|V6|K10)\b|G91[05]\b|MX Keys(?!.*Mini)|ATK A98/i.test(name)) return "full";
  return undefined;
}

const hasPad = (code: string): boolean => code.startsWith("Numpad") || code === "NumLock";

export function descriptorHint(usages: number[]): Preset | undefined {
  const set = new Set(usages);
  // Require a real typing block. Ignore boot arrays, modifier-only collections
  // and continuous ranges that include every language / function extension.
  if (set.size > 112 || !Array.from({length:36},(_,i)=>4+i).every(u=>set.has(u))) return;
  if (set.has(0) || set.has(255) || (set.has(50) && set.has(49) && set.has(100))) return;
  const size = set.has(89) && set.has(98) ? "full" :
    set.has(69) ? (set.has(73) && set.has(70) ? "tkl" : "75") : set.has(82) ? "65" : "60";
  return {size,iso:set.has(100)};
}

export function driverLayout(workspace?: KeyboardWorkspace): Report | undefined {
  const via = workspace?.via;
  const kc = workspace?.keychron;
  const definition = via?.definition;
  const cells: Cell[] = [];
  const add = (shape: Cell, keycode?: number): void => {
    const code = keycode == null ? null : keycode === 0x32 ? "Backslash" : viaEventCodeFromKeycode(keycode);
    const label = !code && keycode != null ? describeViaKeycode(keycode,via?.protocolVersion ?? 12).label : undefined;
    cells.push({...shape,code:code ?? shape.code,label});
  };
  if (definition && via) {
    for (const k of viaActiveKeys(definition,via.layoutChoices)) {
      if (k.row < 0) continue;
      add({...k,code:"M"+k.row+"-"+k.col,rotation:k.r},via.keymap?.[0]?.[k.row*definition.matrix.cols+k.col]);
    }
  } else if (kc?.layout.physical) {
    for (const k of kc.layout.keys) {
      if (k.row < 0) continue;
      add({...k,code:"M"+k.row+"-"+k.col},kc.keymap?.[k.row]?.[k.col]);
    }
  }
  if (!cells.length) return;
  const iso = cells.some(k=>k.code==="IntlBackslash" || (k.code==="Enter" && k.h>1));
  const size = cells.some(k=>hasPad(k.code)) || cells.length>90 ? "full" :
    cells.length>=86 ? "tkl" : cells.length>=75 ? "75" : cells.length>=64 ? "65" : "60";
  return {size,iso,cells,source:definition ? (via?.definitionSource==="vial" ? "vial" : "via") : "driver"};
}

export function layoutFor(state: LayoutState, hints: Hints = {}): Layout {
  const { seen, choice, learned } = state;
  const model = modelSize(hints.model ?? "");
  const descriptor = descriptorHint(hints.usages ?? []);
  const report = choice ? undefined : hints.report;
  const base = choice ?? report ?? descriptor;
  let size = choice?.size ?? report?.size ?? model ?? descriptor?.size ?? "tkl";
  let source: Layout["source"] = choice ? "choice" : report?.source ?? (model ? "model" : descriptor ? "descriptor" : "guess");
  const iso = choice?.iso ?? report?.iso ?? (seen.includes("IntlBackslash") || Boolean(base?.iso) || /\bISO\b/i.test(hints.model ?? ""));
  if (!choice && !report && (!model || learned)) {
    if (seen.some(hasPad)) size = "full";
    else if (learned && !model && seen.length >= 50) {
      const hasFunctionRow = seen.some(code=>/^F([1-9]|1[012])$/.test(code));
      const hasNavBlock = ["Insert", "Home", "Delete", "End"].every(code=>seen.includes(code));
      size = hasFunctionRow ? (hasNavBlock ? "tkl" : "75")
        : seen.some(code=>code.startsWith("Arrow")) ? "65" : "60";
    }
    else if (["60","65"].includes(size) && seen.some(code=>/^F([1-9]|1[012])$/.test(code))) size = "75";
    else if (size==="60" && seen.some(code=>code.startsWith("Arrow"))) size="65";
    if (seen.some(hasPad) || seen.includes("IntlBackslash") || (descriptor && size !== descriptor.size)) source="typing";
  }
  const all = report?.cells ?? presetKeys({size,iso});
  const cells = learned ? all.filter(k=>seen.includes(k.code)) : all;
  const extras = seen.filter(code=>!cells.some(k=>k.code===code));
  return {size,iso,source:learned ? "learned" : source,cells,extras};
}

// Persist a sorted set of identities only. Never retain typing order, repeats or timestamps.
export function remember(state: LayoutState, code: string): LayoutState {
  return state.seen.includes(code) ? state : {...state,seen:[...state.seen,code].sort()};
}

function storageKey(id: string | null): string | null {
  const key = normalizeVidPid(id);
  return key ? "gearpulse.keyboard.layout.v1." + key : null;
}

export function loadLayout(id: string | null, storage?: Pick<Storage,"getItem">): LayoutState {
  const key = storageKey(id);
  if (key) try {
    const data = JSON.parse((storage ?? localStorage).getItem(key) ?? "null");
    if (Array.isArray(data?.seen)) {
      const seen = [...new Set<string>(data.seen.filter((s:unknown)=>typeof s==="string" && /^[a-z0-9]{1,32}$/i.test(s)))];
      const choice = data.choice;
      if (sizes.includes(choice?.size) && typeof choice.iso==="boolean") return {seen,choice};
      return data.learned === true ? {seen,learned:true} : {seen};
    }
  } catch { /* Damaged or blocked storage should not disable live testing. */ }
  return {seen:[]};
}

export function saveLayout(id: string | null, state: LayoutState, storage?: Pick<Storage,"setItem">): void {
  const key = storageKey(id);
  if (key) try {
    (storage ?? localStorage).setItem(key, JSON.stringify(state));
  } catch { /* Session-only when preferences cannot be written. */ }
}
