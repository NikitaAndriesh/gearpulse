import { AlertTriangle, Check, EyeOff, Save, Trash2, type LucideIcon } from "lucide-react";
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { SwitchButton } from "../../shared/ui";
import { useHubLocale, useHubT } from "../i18n";
import type { Notify } from "../types";

export type ReadbackStatus = "verified" | "mismatch" | "no-readback" | "pending" | "preview";

export interface ReadbackBadge {
  status: ReadbackStatus;
  text: string;
  title?: string;
}

export function VerifyPill({ badge }: { badge?: ReadbackBadge | null }): ReactNode {
  if (!badge) return null;
  const Icon =
    badge.status === "verified"
      ? Check
      : badge.status === "mismatch"
        ? AlertTriangle
        : badge.status === "no-readback"
          ? EyeOff
          : null;
  return (
    <span className={`hs-verify-pill is-${badge.status}`} title={badge.title ?? badge.text}>
      {Icon ? <Icon size={10} strokeWidth={2.3} aria-hidden="true" /> : null}
      <span>{badge.text}</span>
    </span>
  );
}

export function HeadsetSliderRow({
  feature,
  icon: Icon,
  title,
  valueLabel,
  verifyBadge,
  min,
  max,
  step = 1,
  value,
  disabled,
  ariaLabel,
  ariaValueText,
  hint,
  simple = false,
  onInput,
  onCommit,
}: {
  feature: string;
  icon?: LucideIcon;
  title: string;
  valueLabel: string;
  verifyBadge?: ReadbackBadge | null;
  min: number;
  max: number;
  step?: number;
  value: number;
  disabled: boolean;
  ariaLabel: string;
  ariaValueText?: string;
  hint?: string;
  simple?: boolean;
  onInput: (next: number) => void;
  onCommit: () => void;
}): ReactNode {
  const fillPct = max > min ? ((value - min) / (max - min)) * 100 : 0;
  return (
    <div
      data-feature={feature}
      className={`hs-slider${simple ? " is-simple" : ""}`}
      title={hint ? `${title}: ${valueLabel} — ${hint}` : `${title}: ${valueLabel}`}
    >
      <div className="hs-slider-head">
        <span className="hs-slider-name">
          {Icon ? <Icon size={13} strokeWidth={1.9} aria-hidden="true" /> : null}
          <span>{title}</span>
          <VerifyPill badge={verifyBadge} />
        </span>
        <strong className="hs-slider-val">{valueLabel}</strong>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        aria-label={ariaLabel}
        aria-valuetext={ariaValueText}
        style={{ "--fill": `${fillPct}%` } as CSSProperties}
        onChange={(event) => onInput(Number(event.currentTarget.value))}
        onPointerUp={onCommit}
        onKeyUp={onCommit}
      />
      {hint ? <span className="hs-slider-hint">{hint}</span> : null}
    </div>
  );
}

export function HeadsetChoiceRow({
  feature,
  icon: Icon,
  title,
  options,
  selectedIndex,
  verifyBadge,
  disabled,
  onSelect,
}: {
  feature: string;
  icon?: LucideIcon;
  title: string;
  options: readonly string[];
  selectedIndex: number | undefined;
  verifyBadge?: ReadbackBadge | null;
  disabled: boolean;
  onSelect: (index: number, label: string) => void;
}): ReactNode {
  return (
    <div data-feature={feature} className="hs-choice-block">
      <div className="hs-slider-head">
        <span className="hs-slider-name">
          {Icon ? <Icon size={13} strokeWidth={1.9} aria-hidden="true" /> : null}
          <span>{title}</span>
          <VerifyPill badge={verifyBadge} />
        </span>
      </div>
      <div className="hub-choice-row">
        {options.map((label, index) => (
          <button
            key={label}
            type="button"
            className={`hub-choice${selectedIndex === index ? " is-active" : ""}`}
            disabled={disabled}
            aria-pressed={selectedIndex === index}
            onClick={() => onSelect(index, label)}
          >
            {label}
          </button>
        ))}
      </div>
    </div>
  );
}

export function HeadsetToggleRow({
  feature,
  icon: Icon,
  title,
  description,
  verifyBadge,
  value,
  disabled,
  onChange,
}: {
  feature?: string;
  icon: LucideIcon;
  title: string;
  description: string;
  verifyBadge?: ReadbackBadge | null;
  value: boolean;
  disabled: boolean;
  onChange: (next: boolean) => void;
}): ReactNode {
  return (
    <div className="hs-toggle-row" data-feature={feature} title={description}>
      <span className="hs-toggle-text">
        <span className="hs-slider-name">
          <Icon size={13} strokeWidth={1.9} aria-hidden="true" />
          <span>{title}</span>
          <VerifyPill badge={verifyBadge} />
        </span>
        <span className="hs-slider-hint">{description}</span>
      </span>
      <SwitchButton value={value} label={title} disabled={disabled} onChange={onChange} />
    </div>
  );
}

export interface CustomEqPreset {
  name: string;
  values: number[];
}

export function readStoredEqPresets(
  storage: string,
  valid: (v: number[]) => boolean,
): CustomEqPreset[] {
  const key = "gear.profiles.v1." + storage;
  try {
    const list: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    if (Array.isArray(list)) {
      return list.filter(
        (item: unknown): item is CustomEqPreset =>
          typeof item === "object" &&
          item !== null &&
          "name" in item &&
          typeof item.name === "string" &&
          "values" in item &&
          Array.isArray(item.values) &&
          valid(item.values),
      );
    }
  } catch {
    // Ignore unreadable local profiles.
  }
  return [];
}

export function CustomEqPresetBar({
  storage,
  values,
  valid,
  disabled = false,
  onApplyPreset,
  notify,
}: {
  storage: string;
  values: number[];
  valid: (v: number[]) => boolean;
  disabled?: boolean;
  onApplyPreset: (values: number[], name: string) => void;
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const ru = useHubLocale() === "ru";
  const key = "gear.profiles.v1." + storage;
  const [name, setName] = useState("");
  const [items, setItems] = useState<CustomEqPreset[]>(() => readStoredEqPresets(storage, valid));

  useEffect(() => {
    setItems(readStoredEqPresets(storage, valid));
    setName("");
  }, [storage]);

  const trimmed = name.trim();
  const existingByName = items.find((p) => p.name === trimmed);
  const activeCustom = items.find(
    (p) => p.values.length === values.length && p.values.every((v, i) => values[i] === v),
  );

  function persist(next: CustomEqPreset[], message: string, clearName = false): void {
    try {
      localStorage.setItem(key, JSON.stringify(next));
      setItems(next);
      if (clearName) setName("");
      notify("success", message);
    } catch {
      notify("error", t.headsets.presetSaveFailed);
    }
  }

  function handleSave(): void {
    if (!trimmed || !valid(values)) return;
    const next = items.filter((p) => p.name !== trimmed);
    next.push({ name: trimmed, values: values.slice() });
    persist(next, t.headsets.presetSaved);
  }

  function handleDelete(targetName: string): void {
    const next = items.filter((p) => p.name !== targetName);
    persist(next, t.headsets.presetDeleted, targetName === trimmed);
  }

  return (
    <div className="hs-custom-presets">
      {items.length > 0 && (
        <div className="hs-custom-chips" role="group" aria-label={t.headsets.customPresetsLabel}>
          <span className="hs-custom-label">{t.headsets.customPresetsLabel}:</span>
          {items.map((preset) => {
            const isActive =
              preset.values.length === values.length &&
              preset.values.every((v, i) => values[i] === v);
            return (
              <span key={preset.name} className={`hs-custom-chip-wrap${isActive ? " is-active" : ""}`}>
                <button
                  type="button"
                  className={`hs-preset-chip hs-custom-chip${isActive ? " is-active" : ""}`}
                  aria-pressed={isActive}
                  disabled={disabled}
                  onClick={() => {
                    setName(preset.name);
                    onApplyPreset(preset.values.slice(), preset.name);
                  }}
                >
                  {preset.name}
                </button>
                <button
                  type="button"
                  className="hs-custom-del"
                  disabled={disabled}
                  aria-label={`${t.headsets.deletePreset} ${preset.name}`}
                  title={t.headsets.deletePreset}
                  onClick={() => handleDelete(preset.name)}
                >
                  <Trash2 size={11} aria-hidden="true" />
                </button>
              </span>
            );
          })}
        </div>
      )}

      <div className="hs-preset-save-row">
        {items.length > 0 && (
          <select
            className="hs-preset-select"
            aria-label={t.headsets.customPresetsLabel}
            disabled={disabled}
            value={activeCustom?.name ?? ""}
            onChange={(event) => {
              const selected = items.find((p) => p.name === event.currentTarget.value);
              if (selected) {
                setName(selected.name);
                onApplyPreset(selected.values.slice(), selected.name);
              }
            }}
          >
            <option value="">{t.headsets.customPresetsLabel}</option>
            {items.map((p) => (
              <option key={p.name} value={p.name}>
                {p.name}
              </option>
            ))}
          </select>
        )}
        <input
          className="hs-preset-input"
          maxLength={36}
          aria-label={t.headsets.presetNamePlaceholder}
          placeholder={ru ? "Название своего пресета…" : "New preset name…"}
          disabled={disabled}
          value={name}
          onChange={(event) => setName(event.currentTarget.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && trimmed && valid(values)) {
              event.preventDefault();
              handleSave();
            }
          }}
        />
        <button
          type="button"
          className="om-btn is-sm hs-save-preset-btn"
          disabled={disabled || !trimmed || !valid(values)}
          onClick={handleSave}
        >
          <Save size={13} aria-hidden="true" />
          {existingByName ? t.headsets.updatePreset : t.headsets.saveAsMyPreset}
        </button>
        {existingByName && (
          <button
            type="button"
            className="om-btn is-sm"
            disabled={disabled}
            aria-label={t.headsets.deletePreset}
            title={t.headsets.deletePreset}
            onClick={() => handleDelete(existingByName.name)}
          >
            <Trash2 size={13} aria-hidden="true" />
          </button>
        )}
      </div>
    </div>
  );
}
