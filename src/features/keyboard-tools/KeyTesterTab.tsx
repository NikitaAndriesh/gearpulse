import {
  Activity,
  AlertTriangle,
  Keyboard,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useHubT } from "../../hub/i18n";
import type { KeyboardView } from "../../device/types";
import { useKeyCapture } from "./useKeyCapture";
import { KeyboardDiagram } from "./KeyboardDiagram";
import { driverLayout, layoutFor, loadLayout, physicalCode, remember, saveLayout, sizes, type Preset } from "./layout";
import type { KeyboardGroup } from "./keyboards";
import type { CaptureStopReason, RawKeyEventPayload } from "./types";

interface ChatterFinding {
  keySignature: string;
  keyName: string;
  count: number;
  minGapMs: number;
  lastDevice: string;
}

export function KeyTesterTab({
  selectedVidPid,
  source, devices, onSelect, refreshDevices, scanError, keyboard,
}: {
  selectedVidPid: string | null;
  source?: KeyboardGroup;
  devices: KeyboardGroup[];
  onSelect: (id: string) => void;
  refreshDevices: () => void;
  scanError: string | null;
  keyboard: KeyboardView | null;
}): ReactNode {
  const t = useHubT();
  const kt = t.keyboardTools;
  const [state, setState] = useState(() => loadLayout(selectedVidPid));
  const [learning, setLearning] = useState(false);
  const [picker, setPicker] = useState(false);
  const [stopNotice, setStopNotice] = useState<string | null>(null);
  useEffect(() => {
    if (!learning) return;
    // Space, Enter, and Esc should test the key without activating Save/Stop buttons.
    const preventActivation = (event: KeyboardEvent): void => {
      if (["Space", "Enter", "NumpadEnter", "Escape"].includes(event.code)) {
        event.preventDefault();
        event.stopPropagation();
      }
    };
    window.addEventListener("keydown", preventActivation, true);
    return () => window.removeEventListener("keydown", preventActivation, true);
  }, [learning]);
  const hints = useMemo(() => ({
    report: driverLayout(keyboard?.workspace),
    model: keyboard?.name ?? source?.name,
    usages: source?.interfaces.flatMap(item => item.keyUsages ?? []),
  }), [keyboard, source]);
  useEffect(() => { saveLayout(selectedVidPid, state); }, [selectedVidPid, state]);
  const [chatterThresholdMs, setChatterThresholdMs] = useState(50);

  const [heldKeys, setHeldKeys] = useState<ReadonlyMap<string, string>>(() => new Map());
  const [testedKeys, setTestedKeys] = useState<ReadonlySet<string>>(() => new Set());
  const [peakNkro, setPeakNkro] = useState(0);
  const [events, setEvents] = useState<RawKeyEventPayload[]>([]);
  const [chatterMap, setChatterMap] = useState<ReadonlyMap<string, ChatterFinding>>(() => new Map());

  const lastReleaseUs = useRef<Map<string, number>>(new Map());
  const layout = useMemo(() => layoutFor(learning ? {seen:[...testedKeys]} : state, hints),
    [state, learning, testedKeys, hints]);
  const origins = {
    guess: kt.layoutGuess, choice: kt.layoutChoice, typing: kt.layoutTyping, learned: kt.layoutLearned,
    model: kt.layoutModel, descriptor: kt.layoutDescriptor, driver: kt.layoutDriver, via: "VIA", vial: "Vial",
  };
  const total = layout.cells.length + layout.extras.length;
  const handleCaptureStopped = (reason: CaptureStopReason): void => {
    setLearning(false);
    setHeldKeys(new Map());
    setStopNotice(kt.learningStoppedNotice(reason));
  };
  const { capturing, captureError } = useKeyCapture(
    true,
    source,
    (ev) => {
      const sig = physicalCode(ev.vk, ev.scanCode, ev.extended);
      if (ev.isDown && !ev.isRepeat && !learning) setState((prev) => remember(prev, sig));
      if (ev.isDown && !ev.isRepeat) {
        const prevUpUs = lastReleaseUs.current.get(sig);
        if (prevUpUs !== undefined) {
          const gapMs = (ev.timestampUs - prevUpUs) / 1000;
          if (gapMs >= 0 && gapMs <= chatterThresholdMs) {
            setChatterMap((prev) => {
              const next = new Map(prev);
              const cur = next.get(sig);
              next.set(sig, {
                keySignature: sig,
                keyName: ev.keyName,
                count: (cur?.count ?? 0) + 1,
                minGapMs: cur ? Math.min(cur.minGapMs, gapMs) : gapMs,
                lastDevice: ev.vidPid ? `${ev.deviceName} (${ev.vidPid})` : ev.deviceName,
              });
              return next;
            });
          }
        }
        setTestedKeys((prev) => {
          if (prev.has(sig)) return prev;
          const next = new Set(prev);
          next.add(sig);
          return next;
        });
        setHeldKeys((prev) => {
          const next = new Map(prev);
          next.set(sig, ev.keyName);
          setPeakNkro((peak) => Math.max(peak, next.size));
          return next;
        });
      } else if (!ev.isDown) {
        lastReleaseUs.current.set(sig, ev.timestampUs);
        setHeldKeys((prev) => {
          if (!prev.has(sig)) return prev;
          const next = new Map(prev);
          next.delete(sig);
          return next;
        });
      }

      setEvents((prev) => [ev, ...prev].slice(0, 60));
    },
    {
      captureAll: learning,
      singlePhysicalKeyboard: devices.length === 1,
      onCaptureStopped: handleCaptureStopped,
    },
  );

  const resetSession = (): void => {
    setHeldKeys(new Map());
    setTestedKeys(new Set());
    setPeakNkro(0);
    setEvents([]);
    setChatterMap(new Map());
    lastReleaseUs.current.clear();
  };

  const choose = (choice?: Preset): void => {
    setState(prev => choice ? { seen: prev.seen, choice } : { seen: prev.seen });
  };
  const sizeName = (preset: Preset): string => {
    if (preset.size === "full") return "Full " + (preset.iso ? 105 : 104);
    if (preset.size === "tkl") return "TKL " + (preset.iso ? 88 : 87);
    return preset.size + "%";
  };
  const lastEvent = events[0] ?? null;
  const chatterList = useMemo(() => [...chatterMap.values()], [chatterMap]);
  const totalChatterEvents = chatterList.reduce((acc, item) => acc + item.count, 0);

  return (
    <div className="kt-stack">
      <section className="hub-card">
        <header className="hub-card-head">
          <div>
            <h2 className="hub-card-title">{kt.testerTitle}</h2>
            <p className="hub-card-meta">{kt.testerSubtitle}</p>
          </div>
          <div className="kt-head-actions">
            <span className={`kt-status-pill${capturing ? " is-live" : ""}`}>
              <span className="kt-status-dot" aria-hidden="true" />
              {capturing ? kt.testerLive : kt.testerStopped}
            </span>
            <button type="button" className="om-btn is-sm is-ghost" onClick={refreshDevices}>
              <RefreshCw size={13} aria-hidden="true" />
              {kt.refreshDevices}
            </button>
            <button type="button" className="om-btn is-sm is-ghost" onClick={resetSession}>
              <RotateCcw size={13} aria-hidden="true" />
              {kt.resetTest}
            </button>
          </div>
        </header>

        {captureError || scanError ? (
          <div className="kt-warning-strip" role="alert">
            <AlertTriangle size={15} aria-hidden="true" />
            <span>{captureError ?? scanError}</span>
          </div>
        ) : null}

        <div className="kt-toolbar">
          <label className="kt-field">
            <span>{kt.sourceKeyboard}</span>
            <select value={source?.id ?? ""} onChange={e => onSelect(e.currentTarget.value)}>
              {!source && <option value="">{kt.noRawKeyboards}</option>}
              {devices.map(dev => (
                <option key={dev.id} value={dev.id}>{dev.name} · {dev.vidPid ?? dev.transport}</option>
              ))}
            </select>
          </label>

          <label className="kt-field kt-threshold">
            <span>
              {kt.chatterThreshold} · <strong>{chatterThresholdMs} {kt.ms}</strong>
            </span>
            <input
              type="range"
              min={5}
              max={200}
              step={5}
              value={chatterThresholdMs}
              onInput={(e) => setChatterThresholdMs(Number(e.currentTarget.value))}
            />
          </label>
        </div>

        <div className="kt-layout-bar">
          <div>
            <strong>{kt.layoutLabel} · {layout.source === "learned" ? kt.layoutLearned :
              layout.source === "via" || layout.source === "vial" || layout.source === "driver"
                ? keyboard?.name : sizeName(layout) + (layout.iso ? " ISO" : " ANSI")}</strong>
            <span className="kt-muted"> · {layout.source === "learned" ? total : origins[layout.source]}</span>
          </div>
          <div className="kt-head-actions">
            {learning ? <>
              <button type="button" className="om-btn is-sm is-ghost" onClick={() => {
                setLearning(false);
                setHeldKeys(new Map());
                setStopNotice(null);
              }}>{kt.layoutStop}</button>
              <button type="button" className="om-btn is-sm is-primary" disabled={!testedKeys.size} onClick={() => {
                setState({ seen: [...testedKeys].sort(), learned: true });
                setLearning(false);
                setHeldKeys(new Map());
                setStopNotice(null);
              }}>{kt.layoutSave} · {testedKeys.size}</button>
            </> : <>
              <button type="button" className="om-btn is-sm is-ghost" aria-expanded={picker} onClick={() => setPicker(!picker)}>{kt.layoutChange}</button>
              <button type="button" className="om-btn is-sm is-primary" disabled={!capturing || !source} onClick={() => {
                resetSession();
                setPicker(false);
                setStopNotice(null);
                setLearning(true);
              }}>{kt.layoutLearn}</button>
            </>}
          </div>
        </div>
        {picker && <div className="kt-preset-options">
          <button type="button" className="om-btn is-sm" aria-pressed={!state.choice && !state.learned} onClick={() => choose()}>{kt.layoutAuto}</button>
          {sizes.map(size => <button type="button" className="om-btn is-sm" key={size} aria-pressed={layout.size===size}
            onClick={() => choose({size,iso:layout.iso})}>{sizeName({size,iso:layout.iso})}</button>)}
          <span className="kt-divider" />
          {[false,true].map(iso => <button type="button" className="om-btn is-sm" key={String(iso)} aria-pressed={layout.iso===iso}
            onClick={() => choose({size:layout.size,iso})}>{iso ? "ISO" : "ANSI"}</button>)}
        </div>}
        {learning && (
          <div className="kt-warning-strip is-capture" role="status">
            <AlertTriangle size={15} aria-hidden="true" />
            <div>
              <strong>{kt.layoutInstructions}</strong>
              <p className="kt-muted">{kt.layoutSafetyHint}</p>
            </div>
          </div>
        )}
        {!learning && stopNotice ? (
          <div className="kt-warning-strip" role="status">
            <ShieldCheck size={15} aria-hidden="true" />
            <span>{stopNotice}</span>
          </div>
        ) : null}
        <KeyboardDiagram layout={layout} held={heldKeys} tested={testedKeys} chatter={chatterMap} />
        <div className="kt-legend">
          <span>{kt.pressed}</span><span>{kt.tested}</span><span>{kt.chatter}</span>
        </div>
        <div className="kt-stats-grid">
          <div className="kt-stat">
            <span className="kt-stat-label">{kt.nkroCurrent}</span>
            <strong className="kt-stat-value">{heldKeys.size}</strong>
            <span className="kt-stat-sub">
              {heldKeys.size > 0 ? [...heldKeys.values()].join(" + ") : kt.pressAnyKeys}
            </span>
          </div>
          <div className="kt-stat">
            <span className="kt-stat-label">{kt.nkroPeak}</span>
            <strong className="kt-stat-value">{peakNkro}</strong>
            <span className="kt-stat-sub">
              {peakNkro >= 6 ? kt.nkroOk : kt.nkroHint}
            </span>
          </div>
          <div className="kt-stat">
            <span className="kt-stat-label">{kt.keysTested}</span>
            <strong className="kt-stat-value">
              {testedKeys.size} / {total}
            </strong>
            <span className="kt-stat-sub">{kt.visualCoverage}</span>
          </div>
          <div className={`kt-stat${totalChatterEvents > 0 ? " is-warn" : ""}`}>
            <span className="kt-stat-label">{kt.chatterCount}</span>
            <strong className="kt-stat-value">{totalChatterEvents}</strong>
            <span className="kt-stat-sub">
              {totalChatterEvents > 0
                ? kt.chatterFlagged(chatterList.length)
                : kt.chatterClean(chatterThresholdMs)}
            </span>
          </div>
        </div>

        <p className="kt-privacy">{kt.savedKeys}</p>
      </section>

      {chatterList.length > 0 ? (
        <section className="hub-card kt-chatter-card">
          <header className="hub-card-head">
            <div>
              <h3 className="hub-card-title">{kt.chatterReportTitle}</h3>
              <p className="hub-card-meta">{kt.chatterReportHint(chatterThresholdMs)}</p>
            </div>
          </header>
          <ul className="kt-chatter-list">
            {chatterList.map((item) => (
              <li key={item.keySignature} className="kt-chatter-row">
                <strong>{item.keyName}</strong>
                <span>{kt.chatterMinGap(item.minGapMs.toFixed(1), item.count)}</span>
                <span className="kt-muted">{item.lastDevice}</span>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      <div className="kt-two-col">
        <section className="hub-card">
          <header className="hub-card-head">
            <div>
              <h3 className="hub-card-title">{kt.lastEventTitle}</h3>
              <p className="hub-card-meta">{kt.lastEventMeta}</p>
            </div>
            <Keyboard size={16} aria-hidden="true" />
          </header>
          {lastEvent ? (
            <dl className="kt-kv-grid">
              <div>
                <dt>{kt.colKey}</dt>
                <dd>{lastEvent.keyName}</dd>
              </div>
              <div>
                <dt>{kt.colState}</dt>
                <dd>
                  {lastEvent.isDown
                    ? lastEvent.isRepeat
                      ? kt.stateRepeat
                      : kt.stateDown
                    : kt.stateUp}
                </dd>
              </div>
              <div>
                <dt>{kt.colVk}</dt>
                <dd>0x{lastEvent.vk.toString(16).toUpperCase().padStart(2, "0")} ({lastEvent.vk})</dd>
              </div>
              <div>
                <dt>{kt.colScan}</dt>
                <dd>
                  0x{lastEvent.fullScanCode.toString(16).toUpperCase().padStart(4, "0")}
                  {lastEvent.extended ? " (E0/E1)" : ""}
                </dd>
              </div>
              <div className="kt-kv-wide">
                <dt>{kt.colSource}</dt>
                <dd>
                  {lastEvent.deviceName}
                  {lastEvent.vidPid ? ` · ${lastEvent.vidPid}` : ""}
                </dd>
              </div>
            </dl>
          ) : (
            <p className="kt-empty-note">{kt.pressAnyKeys}</p>
          )}
        </section>

        <section className="hub-card">
          <header className="hub-card-head">
            <div>
              <h3 className="hub-card-title">{kt.detectedKeyboardsTitle}</h3>
              <p className="hub-card-meta">{kt.detectedKeyboardsMeta}</p>
            </div>
            <ShieldCheck size={16} aria-hidden="true" />
          </header>
          {devices.length === 0 ? (
            <p className="kt-empty-note">{kt.noRawKeyboards}</p>
          ) : (
            <ul className="kt-device-list">
              {devices.map((dev) => (
                <li key={dev.id} className="kt-device-row">
                  <details>
                    <summary><strong>{dev.name}</strong> · {dev.vidPid ?? dev.transport}
                      <span className="kt-muted"> · {kt.interfaces} {dev.interfaces.length}</span>
                    </summary>
                    {dev.interfaces.map(item => <code key={item.handle}>{item.transport} · {item.handle} · {item.interfacePath}</code>)}
                  </details>
                  <button type="button" className="om-btn is-sm is-ghost" disabled={source?.id === dev.id}
                    onClick={() => onSelect(dev.id)}>{source?.id === dev.id ? kt.filtered : kt.filterBtn}</button>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      <section className="hub-card">
        <header className="hub-card-head">
          <div>
            <h3 className="hub-card-title">{kt.eventLogTitle}</h3>
            <p className="hub-card-meta">{kt.eventLogMeta}</p>
          </div>
          <Activity size={16} aria-hidden="true" />
        </header>
        <div className="kt-log-wrap">
          <table className="kt-log-table">
            <thead>
              <tr>
                <th>{kt.colState}</th>
                <th>{kt.colKey}</th>
                <th>{kt.colVk}</th>
                <th>{kt.colScan}</th>
                <th>{kt.colSource}</th>
              </tr>
            </thead>
            <tbody>
              {events.length === 0 ? (
                <tr>
                  <td colSpan={5} className="kt-muted">
                    {kt.pressAnyKeys}
                  </td>
                </tr>
              ) : (
                events.slice(0, 30).map((ev) => (
                  <tr key={ev.seq}>
                    <td>
                      <span
                        className={`kt-dir-badge ${
                          ev.isDown ? (ev.isRepeat ? "is-repeat" : "is-down") : "is-up"
                        }`}
                      >
                        {ev.isDown ? (ev.isRepeat ? kt.stateRepeat : kt.stateDown) : kt.stateUp}
                      </span>
                    </td>
                    <td>
                      <strong>{ev.keyName}</strong>
                    </td>
                    <td>
                      <code>0x{ev.vk.toString(16).toUpperCase().padStart(2, "0")}</code>
                    </td>
                    <td>
                      <code>0x{ev.fullScanCode.toString(16).toUpperCase().padStart(4, "0")}</code>
                    </td>
                    <td className="kt-muted">
                      {ev.vidPid ?? ev.deviceName}
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
