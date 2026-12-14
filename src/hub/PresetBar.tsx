import { useState, type ReactNode } from "react";
import { Save, Trash2 } from "lucide-react";
import { useHubLocale } from "./i18n";
import type { Notify } from "./types";

interface Preset { name: string; values: number[] }

export function PresetBar({ storage, values, change, valid, notify, disabled = false }: {
  storage: string; values: number[]; change: (v: number[]) => void;
  valid: (v: number[]) => boolean; notify: Notify; disabled?: boolean;
}): ReactNode {
  const ru = useHubLocale() === "ru";
  const key = "gear.profiles.v1." + storage;
  const [name, setName] = useState("");
  const [items, setItems] = useState<Preset[]>(() => {
    try {
      const list: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
      if (Array.isArray(list)) return list.filter((item: unknown): item is Preset =>
        typeof item === "object" && item !== null && "name" in item && typeof item.name === "string"
        && "values" in item && Array.isArray(item.values) && valid(item.values));
    } catch { /* Ignore unreadable local profiles. */ }
    return [];
  });
  const current = items.find(p => p.name === name.trim());
  function save(remove: boolean): void {
    const next = items.filter(p => p !== current);
    if (!remove) next.push({name:name.trim(),values:values.slice()});
    try {
      localStorage.setItem(key,JSON.stringify(next));
      setItems(next);
      if (remove) setName("");
      notify("success", remove ? (ru ? "Пресет удалён" : "Preset deleted") : (ru ? "Пресет сохранён" : "Preset saved"));
    } catch { notify("error", ru ? "Не удалось записать пресет" : "Could not save presets"); }
  }
  return <div className="preset-bar">
    {items.length > 0 && <select aria-label={ru ? "Мои пресеты" : "My presets"} disabled={disabled}
      value={current?.values.every((v,i) => values[i] === v) ? current.name : ""} onChange={e => {
        const selected = items.find(p => p.name === e.currentTarget.value);
        setName(selected?.name ?? "");
        if (selected) change(selected.values.slice());
      }}>
      <option value="">{ru ? "Мои пресеты" : "My presets"}</option>
      {items.map(p => <option key={p.name} value={p.name}>{p.name}</option>)}
    </select>}
    <input maxLength={36} aria-label={ru ? "Имя пресета" : "Preset name"}
      placeholder={ru ? "Имя пресета" : "Preset name"} disabled={disabled}
      value={name} onChange={e => setName(e.currentTarget.value)} />
    <button className="om-btn is-sm" disabled={disabled || !name.trim() || !valid(values)} onClick={() => save(false)}>
      <Save size={13}/>{current ? (ru ? "Обновить" : "Update") : (ru ? "Сохранить" : "Save")}
    </button>
    {current && <button className="om-btn is-sm" disabled={disabled} aria-label={ru ? "Удалить пресет" : "Delete preset"}
      onClick={() => save(true)}><Trash2 size={13}/></button>}
  </div>;
}
