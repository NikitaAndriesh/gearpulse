import { useEffect, useState, type ReactNode } from "react";
import { SwitchButton } from "../shared/ui";
import { Check } from "lucide-react";
import { errorMessage, getHubSettings, updateHubSettings } from "./api";
import { useHubLocale, useHubT } from "./i18n";
import { assignmentControls, deviceLayout, mousePoints } from "./deviceLayouts";
import type { MapSelection } from "./DeviceMap";
import type { HidppMouseInfo, HubSettings, Notify } from "./types";

export function MouseAssignments({ mouse, selection, notify, disabled, assign }: {
  mouse: HidppMouseInfo; selection: MapSelection; notify: Notify; disabled: boolean;
  assign: (cid: number, target: number, message: string) => void;
}): ReactNode {
  const lang = useHubLocale() === "ru" ? 1 : 0;
  const t = useHubT();
  const [settings, setSettings] = useState<HubSettings>();
  const wheel = settings?.horizontalWheelVolume;
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    void getHubSettings().then(setSettings)
      .catch((error: unknown) => notify("error", errorMessage(error)));
  }, [notify]);
  const bindWheel = async (patch: Partial<Pick<HubSettings, "horizontalWheelVolume" | "reverseWheelVolume">>): Promise<void> => {
    setSaving(true);
    try {
      const result = await updateHubSettings({ ...await getHubSettings(), ...patch });
      setSettings(result);
    } catch (error: unknown) { notify("error", errorMessage(error)); }
    finally { setSaving(false); }
  };
  const points = assignmentControls(mouse);
  const hasDiagram = !!deviceLayout({ model: mouse.name, headsetId: null });
  const selected = points.find(p => p.id === selection.active) ?? points[0];
  const button = mouse.buttons.find(b => b.cid === selected?.id);
  const label = (id: number): string => points.find(p => p.id === id)?.title[lang] ?? (lang ? "Кнопка " : "Button ") + id;
  const wheelNames = lang ? ["Прокрутка","Громкость"] : ["Horizontal scroll","Volume"];
  const protectedClick = button?.target === 80 && !mouse.buttons.some(b => b.cid !== button.cid && b.target === 80);
  if (!selected) return <div className="hub-control-row">{lang ? "Мышь не сообщила доступных назначений." : "No button assignments reported."}</div>;
  return <div className="button-editor">
    <div className="assignment-options" key={selected.id}>
      <strong>{selected.title[lang]}</strong>
      <div className="hub-choice-row">
        {button ? button.allowed.map(to => <button key={to} type="button" className={"hub-choice" + (to === button.target ? " is-active" : "")}
          aria-pressed={to === button.target} disabled={disabled || (protectedClick && to !== 80)}
          onClick={() => { if (to !== button.target) assign(button.cid, to, label(button.cid)+" → "+label(to)); }}>
            {label(to)}{to === button.cid ? (lang ? " · исходное" : " · default") : ""}
        </button>) : wheelNames.map((name, index) => <button key={name} type="button"
          className={"hub-choice" + (wheel === Boolean(index) ? " is-active" : "")}
          disabled={saving || disabled || wheel === undefined} aria-pressed={wheel === Boolean(index)}
          onClick={() => void bindWheel({ horizontalWheelVolume: Boolean(index) })}>{name}</button>)}
      </div>
      {!button && settings?.horizontalWheelVolume && <div className="hub-control-head">
        <span className="hub-control-title">{t.settings.reverseWheelVolume}</span>
        <SwitchButton label={t.settings.reverseWheelVolume} disabled={saving || disabled}
          value={settings.reverseWheelVolume} onChange={reverseWheelVolume => void bindWheel({ reverseWheelVolume })} />
      </div>}
      <span className="hub-control-hint">{!button ? t.settings.wheelVolumeDescription : protectedClick
        ? lang ? "Сначала назначьте левый клик другой кнопке." : "Assign left click to another button first."
        : lang ? "Действия из памяти мыши. Нажмите, чтобы назначить." : "Choose a supported action to assign it to this button."}</span>
    </div>
    <div className="assignment-grid">
      {points.map((p, index) => {
        const pin = mousePoints.findIndex(point => point.id === p.id);
        const target = mouse.buttons.find(b => b.cid === p.id)?.target;
        const value = target === p.id ? (lang ? "По умолчанию" : "Default")
          : target !== undefined ? label(target) : wheel !== undefined ? wheelNames[Number(wheel)] : "";
        return <button key={p.id} aria-pressed={p.id === selected.id} onClick={() => selection.choose(p)}>
          <b>{!hasDiagram ? index + 1 : pin < 0 ? "+" : pin + 1}</b>
          <span><strong>{p.title[lang]}</strong><small>{value}</small></span>
          {p.id === selected.id && <Check size={15}/>}
        </button>;
      })}
    </div>
  </div>;
}
