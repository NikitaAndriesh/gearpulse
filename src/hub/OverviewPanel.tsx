import { ProductArt } from "./ProductArt";
import { DeviceMap, type MapSelection } from "./DeviceMap";
import {
  AlertTriangle,
  ArrowUpRight,
  ChevronDown,
  AudioLines,
  Moon,
  Pencil,
  Plus,
  Radio,
  RefreshCw,
  Timer,
  WifiOff,
  Zap,
} from "lucide-react";
import {
  useEffect,
  useId,
  useState,
  type FormEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import type { MouseStatus } from "@openmouse/protocol/drivers/mouse-types";
import { BatteryIcon } from "../shared/ui";
import {
  HUB_HISTORY_LIMIT,
  clampPercent,
  describeBatteryEstimate,
  errorMessage,
  formatTimeToEmpty,
  formatUpdatedAt,
  getBatteryEstimate,
  getBatteryHistory,
  isTauriRuntime,
  refreshDevices,
  setDeviceAlias,
} from "./api";
import { useHubT, type HubMessages } from "./i18n";
import type {
  BatteryEstimate,
  BatteryHistoryPoint,
  HubSnapshot,
  Notify,
  UnifiedWirelessDevice,
} from "./types";

type DeviceHealthTone = "charging" | "critical" | "low" | "healthy" | "asleep" | "offline";

function kindLabel(kind: string, t: HubMessages): string {
  switch (kind.toLowerCase()) {
    case "mouse":
      return t.overview.kindMouse;
    case "headset":
      return t.overview.kindHeadset;
    case "keyboard":
      return t.overview.kindKeyboard;
    case "controller":
      return t.overview.kindController;
    default:
      return t.overview.kindOther;
  }
}

function batteryState(device: UnifiedWirelessDevice): MouseStatus["batteryState"] {
  if (device.charging) return "Charging";
  if (device.asleep) return "Unknown";
  return "Discharging";
}

function healthTone(device: UnifiedWirelessDevice): DeviceHealthTone {
  if (!device.connected) return "offline";
  if (device.charging) return "charging";
  if (device.asleep) return "asleep";
  if (device.percent !== null) {
    const pct = clampPercent(device.percent);
    if (pct <= 10) return "critical";
    if (pct <= 20) return "low";
  }
  return "healthy";
}

/** Always-visible inline sparkline with area gradient tinted by device health. */
function BatterySparkline({
  deviceKey,
  tone,
}: {
  deviceKey: string;
  tone: DeviceHealthTone;
}): ReactNode {
  const t = useHubT();
  const [points, setPoints] = useState<BatteryHistoryPoint[] | null>(null);
  const [failed, setFailed] = useState(false);
  const gradientId = `hub-spark-${useId().replace(/[^a-zA-Z0-9_-]/g, "")}`;

  useEffect(() => {
    let alive = true;
    setPoints(null);
    setFailed(false);
    void getBatteryHistory(deviceKey, HUB_HISTORY_LIMIT)
      .then((history) => {
        if (alive) setPoints(history);
      })
      .catch(() => {
        if (alive) setFailed(true);
      });
    return () => {
      alive = false;
    };
  }, [deviceKey]);

  if (failed) {
    return (
      <div className="hub-spark-placeholder">
        <span>{t.overview.historyUnavailable}</span>
      </div>
    );
  }
  if (points === null) {
    return (
      <div className="hub-spark-placeholder is-loading">
        <span>{t.overview.historyLoading}</span>
      </div>
    );
  }
  if (points.length === 0) {
    return (
      <div className="hub-spark-placeholder">
        <span>{t.overview.historyEmpty}</span>
      </div>
    );
  }

  const width = 600;
  const height = 108;
  const padX = 8;
  const padY = 10;
  const first = points[0];
  const last = points[points.length - 1];
  if (!first || !last) return null;

  const span = last.timestampMs - first.timestampMs;
  const coords = points.map((point, index) => {
    const ratio =
      points.length === 1
        ? 0.5
        : span > 0
          ? (point.timestampMs - first.timestampMs) / span
          : index / (points.length - 1);
    const x = padX + ratio * (width - 2 * padX);
    const y = height - padY - (clampPercent(point.percent) / 100) * (height - 2 * padY);
    return { x, y };
  });

  const line = coords
    .map((coord, index) => `${index === 0 ? "M" : "L"}${coord.x.toFixed(1)} ${coord.y.toFixed(1)}`)
    .join(" ");
  const start = coords[0];
  const end = coords[coords.length - 1];
  const area =
    start && end
      ? `${line} L${end.x.toFixed(1)} ${height - padY} L${start.x.toFixed(1)} ${height - padY} Z`
      : "";
  const percents = points.map((point) => clampPercent(point.percent));
  const lowest = Math.min(...percents);
  const highest = Math.max(...percents);
  const current = percents[percents.length - 1] ?? 0;

  return (
    <figure className={`hub-spark is-tone-${tone}`}>
      <svg
        className="hub-spark-svg"
        viewBox={`0 0 ${width} ${height}`}
        preserveAspectRatio="none"
        role="img"
        aria-label={t.overview.historyAria(lowest, highest, current)}
      >
        <defs>
          <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="var(--card-tone)" stopOpacity="0.28" />
            <stop offset="100%" stopColor="var(--card-tone)" stopOpacity="0" />
          </linearGradient>
        </defs>
        {[25, 50, 75].map((level) => {
          const y = height - padY - (level / 100) * (height - 2 * padY);
          return (
            <line
              key={level}
              className="hub-spark-grid"
              x1={padX}
              x2={width - padX}
              y1={y}
              y2={y}
            />
          );
        })}
        {area ? <path d={area} fill={`url(#${gradientId})`} stroke="none" /> : null}
        <path
          className="hub-spark-line"
          d={line}
          fill="none"
          vectorEffect="non-scaling-stroke"
        />
        {end ? (
          <circle
            className="hub-spark-dot"
            cx={end.x}
            cy={end.y}
            r={3.5}
            vectorEffect="non-scaling-stroke"
          />
        ) : null}
      </svg>
      <figcaption className="hub-spark-legend">
        <span>{t.overview.historyTitle}</span>
        <span className="hub-spark-legend-stats">
          <span>{t.overview.historyRange(lowest, highest)}</span>
          <span>·</span>
          <span>{t.overview.historyPoints(points.length)}</span>
        </span>
      </figcaption>
    </figure>
  );
}

/**
 * Runtime or charge forecast loaded automatically for every card. Reloads when
 * charging flips so a card plugged in switches cleanly to time-to-full.
 */
function BatteryEstimateLine({
  deviceKey,
  charging,
  asleep,
}: {
  deviceKey: string;
  charging: boolean;
  asleep: boolean;
}): ReactNode {
  const t = useHubT();
  const [estimate, setEstimate] = useState<BatteryEstimate | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    setEstimate(null);
    setFailed(false);
    void getBatteryEstimate(deviceKey)
      .then((next) => {
        if (alive) setEstimate(next);
      })
      .catch(() => {
        if (alive) setFailed(true);
      });
    return () => {
      alive = false;
    };
  }, [deviceKey, charging]);

  const text = describeBatteryEstimate(estimate);
  let fallback = t.overview.estimateFallback;
  if (asleep) fallback = t.overview.estimateAsleep;
  if (charging) fallback = t.overview.estimateCharging;

  return (
    <div className={`hub-device-estimate${text === null ? " is-pending" : ""}`}>
      <Timer size={13} strokeWidth={2} aria-hidden="true" />
      <span className="hub-device-estimate-text">
        {failed ? t.overview.estimateFailed : text ?? fallback}
      </span>
    </div>
  );
}

function StatusBadge({
  device,
  tone,
}: {
  device: UnifiedWirelessDevice;
  tone: DeviceHealthTone;
}): ReactNode {
  const t = useHubT();
  if (!device.connected) {
    return (
      <span className="hub-device-badge is-offline">
        <WifiOff size={11} strokeWidth={2.2} aria-hidden="true" />
        {t.common.offline}
      </span>
    );
  }
  if (device.charging) {
    return (
      <span className="hub-device-badge is-charging">
        <Zap size={11} strokeWidth={2.2} aria-hidden="true" />
        {t.common.charging}
      </span>
    );
  }
  if (device.asleep) {
    return (
      <span className="hub-device-badge is-asleep">
        <Moon size={11} strokeWidth={2.2} aria-hidden="true" />
        {t.common.asleep}
      </span>
    );
  }
  if (tone === "critical" || tone === "low") {
    return (
      <span className="hub-device-badge is-low">
        <AlertTriangle size={11} strokeWidth={2.2} aria-hidden="true" />
        {t.overview.lowBatteryBadge}
      </span>
    );
  }
  return (
    <span className="hub-device-badge is-healthy">
      <span className="hub-device-badge-dot" aria-hidden="true" />
      {t.common.connected}
    </span>
  );
}

function DeviceCard({ device, onSelectDevice }: {
  device: UnifiedWirelessDevice;
  onSelectDevice: (device: UnifiedWirelessDevice) => void;
}): ReactNode {
  const t = useHubT();
  const tone = healthTone(device);
  const percent = device.percent === null ? null : clampPercent(device.percent);
  return (
    <button type="button" className={`gear-tile is-tone-${tone}`}
      onClick={() => onSelectDevice(device)} title={kindLabel(device.kind, t) + " · " + t.overview.configure}>
      <ProductArt key={device.model} device={device} />
      <span className="gear-caption">
        <strong title={device.name}>{device.name}<ArrowUpRight className="gear-open" size={16} aria-hidden="true" /></strong>
        <span className="gear-connection">
          <StatusBadge device={device} tone={tone} />
          {device.via && <span>{device.via}</span>}
          {percent !== null && <span className="gear-charge">
            <BatteryIcon percent={percent} state={batteryState(device)} />{percent}%
          </span>}
        </span>
      </span>
    </button>
  );
}

export function DeviceSummary({
  selection,
  device,
  onSnapshot,
  notify,
}: {
  device: UnifiedWirelessDevice;
  selection: MapSelection;
  onSnapshot: (snapshot: HubSnapshot) => void;
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const alias = device.name === device.model ? "" : device.name;
  const [historyOpen, setHistoryOpen] = useState(false);
  const [editingAlias, setEditingAlias] = useState(false);
  const [aliasDraft, setAliasDraft] = useState("");
  const [savingAlias, setSavingAlias] = useState(false);

  const tone = healthTone(device);
  const percent = device.percent === null ? null : clampPercent(device.percent);
  const name = device.name;
  const eta = formatTimeToEmpty(device.timeToEmptyMin);

  const beginRename = (event: MouseEvent<HTMLButtonElement>): void => {
    event.stopPropagation();
    setAliasDraft(alias);
    setEditingAlias(true);
  };

  const commitAlias = (event: FormEvent<HTMLFormElement>): void => {
    event.preventDefault();
    const next = aliasDraft.trim();
    if (next === alias) {
      setEditingAlias(false);
      return;
    }
    if (!isTauriRuntime()) {
      setEditingAlias(false);
      notify("info", t.overview.aliasPreview);
      return;
    }
    void (async (): Promise<void> => {
      setSavingAlias(true);
      try {
        await setDeviceAlias(device.key, next);
        setEditingAlias(false);
        notify("success", t.overview.aliasSaved(next));
        try {
          onSnapshot(await refreshDevices());
        } catch (error: unknown) {
          notify("info", t.overview.aliasRefreshFailed(errorMessage(error)));
        }
      } catch (error: unknown) {
        notify("error", t.overview.aliasFailed(device.name, errorMessage(error)));
      } finally {
        setSavingAlias(false);
      }
    })();
  };

  return (
    <aside className={`hub-device-card is-tone-${tone}`} aria-label={name}>
      <DeviceMap device={device} selection={selection} fallback={<ProductArt key={device.model} device={device} editable />} />
      <header className="hub-device-card-head">
        <div className="hub-device-identity">
          <div className="hub-device-name-row">
            <h2 className="hub-device-name" title={name}>
              {name}
            </h2>
            {!device.key.startsWith("hidpp:") && <button
              type="button"
              className="hub-device-rename"
              aria-label={t.overview.rename(name)}
              title={t.overview.renameTitle}
              onClick={beginRename}
            >
              <Pencil size={12.5} strokeWidth={2} aria-hidden="true" />
            </button>}
          </div>
          <div className="hub-device-pills">
            {device.via ? <span className="hub-device-via">{device.via}</span> : null}
            <StatusBadge device={device} tone={tone} />
            {percent !== null && (
              <button className="gear-charge gear-history" type="button" aria-expanded={historyOpen}
                title={t.overview.historyTitle} onClick={() => setHistoryOpen(open => !open)}>
                <BatteryIcon percent={percent} state={batteryState(device)} />{percent}%
                {eta && <span>{t.overview.etaLeft(eta)}</span>}
                <ChevronDown size={13} aria-hidden="true" />
              </button>
            )}
          </div>
        </div>
      </header>

      {editingAlias ? (
        <form
          className="hub-device-alias"
          onSubmit={commitAlias}
          onClick={(event) => event.stopPropagation()}
        >
          <input
            className="hub-device-alias-input"
            type="text"
            value={aliasDraft}
            maxLength={64}
            placeholder={device.model}
            aria-label={t.overview.customNameFor(device.name)}
            disabled={savingAlias}
            autoFocus
            onChange={(event) => setAliasDraft(event.currentTarget.value)}
          />
          <button type="submit" className="om-btn is-sm is-primary" disabled={savingAlias}>
            {savingAlias ? t.common.saving : t.common.save}
          </button>
          <button
            type="button"
            className="om-btn is-sm is-ghost"
            disabled={savingAlias}
            onClick={() => setEditingAlias(false)}
          >
            {t.common.cancel}
          </button>
        </form>
      ) : null}

      {historyOpen && <>
        {!eta && <BatteryEstimateLine deviceKey={device.key} charging={device.charging} asleep={device.asleep} />}
        <BatterySparkline deviceKey={device.key} tone={tone} />
      </>}
    </aside>
  );
}

function ScanningCard(): ReactNode {
  const t = useHubT();
  return (
    <div className="hub-scanning-card" role="status" aria-live="polite">
      <div className="hub-scan-beacon" aria-hidden="true">
        <span className="hub-scan-ring is-outer" />
        <span className="hub-scan-ring is-inner" />
        <span className="hub-scan-core">
          <Radio size={22} strokeWidth={1.9} />
        </span>
      </div>
      <strong className="hub-scan-title">{t.overview.scanningTitle}</strong>
      <p className="hub-scan-body">{t.overview.scanningBody}</p>
      <div className="hub-scan-bar" aria-hidden="true">
        <span className="hub-scan-bar-fill" />
      </div>
    </div>
  );
}

export function OverviewPanel({
  snapshot,
  devices,
  loading,
  refreshing,
  onRefresh,
  onSelectDevice,
  onAddDevice,
  onSystemAudio,
}: {
  snapshot: HubSnapshot;
  devices: UnifiedWirelessDevice[];
  loading: boolean;
  refreshing: boolean;
  onRefresh: () => void;
  onSelectDevice: (device: UnifiedWirelessDevice) => void;
  onAddDevice: () => void;
  onSystemAudio?: () => void;
}): ReactNode {
  const t = useHubT();
  const errors = snapshot.errors ?? [];

  const isInitialScanning = loading && snapshot.updatedAtMs === 0 && devices.length === 0;
  const updatedLabel = snapshot.updatedAtMs
    ? formatUpdatedAt(snapshot.updatedAtMs)
    : isInitialScanning
      ? t.titlebar.scanningStatus
      : t.overview.never;

  return (
    <section className="hub-page hub-overview-page" aria-labelledby="hub-overview-title">
      <header className="hub-page-head">
        <div>
          <h1 id="hub-overview-title" title={t.overview.meta(updatedLabel, devices.length)}>{t.devices.title}</h1>
        </div>
        <div className="hub-head-actions">
          {onSystemAudio && !loading && <button type="button" className="om-btn is-sm" onClick={onSystemAudio}>
            <AudioLines size={15} aria-hidden="true" />{t.dock.audio}
          </button>}
        <button type="button" className="om-btn is-sm gear-add" onClick={onAddDevice}>
          <Plus size={15} aria-hidden="true" />
          {t.overview.addDeviceCta}
        </button>
        </div>
      </header>

      {!isInitialScanning && errors.length > 0 ? (
        <div className="hub-error-strip" role="alert">
          <AlertTriangle size={15} strokeWidth={2} aria-hidden="true" />
          <ul>
            {errors.map((entry) => (
              <li key={entry}>{entry}</li>
            ))}
          </ul>
        </div>
      ) : null}

      <div className="hub-device-grid">
        {isInitialScanning ? (
          <ScanningCard />
        ) : devices.length === 0 ? (
          <div className="hub-empty">
            <WifiOff size={28} strokeWidth={1.6} aria-hidden="true" />
            <strong>{t.overview.emptyTitle}</strong>
            <p>{t.overview.emptyBody}</p>
            <button type="button" className="om-btn is-sm" onClick={onRefresh} disabled={refreshing}>
              <RefreshCw
                size={14}
                strokeWidth={2}
                className={refreshing ? "hub-spin" : undefined}
                aria-hidden="true"
              />
              {t.common.refreshNow}
            </button>
          </div>
        ) : (
          devices.map((device) => (
            <DeviceCard
              key={device.key}
              device={device}
              onSelectDevice={onSelectDevice}
            />
          ))
        )}
      </div>
    </section>
  );
}
