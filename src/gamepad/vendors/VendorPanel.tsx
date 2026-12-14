/**
 * Vendor-specific gamepad settings (KeyLinker BLE, GameSir, 8BitDo, BIGBIG WON ZKM, Flydigi).
 * Exported as `GamepadVendorPanel({ deviceId, vendorId, productId })` for `GamepadPanel`.
 *
 * GearPulse is licensed under AGPL-3.0-or-later.
 */

import { AlertTriangle, Bluetooth, Gamepad2, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { useUiLocale } from "../../shared/ui-locale";
import {
  applyHidVendorPatch,
  applyKeyLinkerPatch,
  emptySafetyStatus,
  emptyVendorScan,
  errorMessage,
  inferHidBrandFromVid,
  isTauriRuntime,
  pickKeyLinkerCandidate,
  readHidVendorConfig,
  readKeyLinkerConfig,
  scanKeyLinkerBle,
  scanVendorGamepads,
  shouldBlockWrites,
  supportsKeyLinkerHint,
  testVendorRumble,
} from "./api";
import { HidVendorEditor } from "./HidVendorEditor";
import { getVendorMessages } from "./i18n";
import { KeyLinkerEditor, type KeyLinkerTabId } from "./KeyLinkerEditor";
import type {
  HidVendorConfig,
  HidVendorPatch,
  KeyLinkerBleCandidate,
  KeyLinkerConfig,
  KeyLinkerPatch,
  VendorBrand,
  VendorScanSnapshot,
} from "./types";
import "./vendors.css";

export interface GamepadVendorPanelProps {
  readonly deviceId: string;
  readonly vendorId: number;
  readonly productId: number;
  /** Editor tab to open first, so the Lighting / Triggers / Mapping tabs land on their section. */
  readonly initialTab?: KeyLinkerTabId;
}

// The panel remounts per GamepadPanel tab; keep the last BLE read so switching tabs does not reconnect.
let keyLinkerCache: { initial: KeyLinkerConfig; draft: KeyLinkerConfig } | null = null;

export function GamepadVendorPanel({
  deviceId,
  vendorId,
  productId,
  initialTab,
}: GamepadVendorPanelProps): ReactNode {
  const locale = useUiLocale();
  const t = useMemo(() => getVendorMessages(locale), [locale]);
  const inTauri = isTauriRuntime();

  const [scan, setScan] = useState<VendorScanSnapshot>(() => emptyVendorScan());
  const [scanningHid, setScanningHid] = useState(false);
  const [bleCandidates, setBleCandidates] = useState<KeyLinkerBleCandidate[]>([]);
  const [scanningBle, setScanningBle] = useState(false);

  const [klInitial, setKlInitial] = useState<KeyLinkerConfig | null>(() => keyLinkerCache?.initial ?? null);
  const [klPrevious, setKlPrevious] = useState<KeyLinkerConfig | null>(null);
  const [klDraft, setKlDraft] = useState<KeyLinkerConfig | null>(() => keyLinkerCache?.draft ?? null);
  const [klStatus, setKlStatus] = useState<"idle" | "verified" | "mismatch" | "restored">("idle");

  const [hidPath, setHidPath] = useState<string | null>(null);
  const [hidInitial, setHidInitial] = useState<HidVendorConfig | null>(null);
  const [hidPrevious, setHidPrevious] = useState<HidVendorConfig | null>(null);
  const [hidDraft, setHidDraft] = useState<HidVendorConfig | null>(null);
  const [hidStatus, setHidStatus] = useState<"idle" | "verified" | "mismatch" | "restored">("idle");

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const safety = scan.safety ?? emptySafetyStatus();
  const writesBlocked = shouldBlockWrites(safety);
  const inferredBrand = inferHidBrandFromVid(vendorId);
  const showBleSection = supportsKeyLinkerHint(vendorId, productId) || inferredBrand === null;

  const refreshHid = useCallback(async () => {
    if (!inTauri) return;
    setScanningHid(true);
    setError(null);
    try {
      const next = await scanVendorGamepads();
      setScan(next);

      const brand = inferHidBrandFromVid(vendorId);
      let matched: { b: VendorBrand; path: string } | null = null;
      if (brand === "gameSir" && next.gamesir[0]) {
        matched = { b: "gameSir", path: next.gamesir[0].path };
      } else if (brand === "eightBitDo" && next.eightbitdo[0]) {
        matched = { b: "eightBitDo", path: next.eightbitdo[0].path };
      } else if (brand === "bigBigWonZkm" && next.zkm.find((z) => !z.idleDongle)) {
        const active = next.zkm.find((z) => !z.idleDongle)!;
        matched = { b: "bigBigWonZkm", path: active.path };
      } else if (brand === "flydigi" && next.flydigi[0]) {
        matched = { b: "flydigi", path: next.flydigi[0].path };
      }

      if (matched) {
        setHidPath(matched.path);
        const cfg = await readHidVendorConfig(matched.b, matched.path);
        setHidInitial(cfg);
        setHidDraft(structuredClone(cfg));
        setHidPrevious(null);
        setHidStatus("idle");
      }
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setScanningHid(false);
    }
  }, [inTauri, vendorId]);

  useEffect(() => {
    void refreshHid();
  }, [deviceId, refreshHid]);

  const handleScanBle = async (): Promise<KeyLinkerBleCandidate[]> => {
    if (!inTauri) return [];
    setScanningBle(true);
    setError(null);
    try {
      const found = await scanKeyLinkerBle(4500);
      setBleCandidates(found);
      return found;
    } catch (err: unknown) {
      setError(errorMessage(err));
      return [];
    } finally {
      setScanningBle(false);
    }
  };

  const handleConnectBle = async (address: string): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      const cfg = await readKeyLinkerConfig(address);
      setKlInitial(cfg);
      setKlDraft(structuredClone(cfg));
      setKlPrevious(null);
      setKlStatus("idle");
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    if (klInitial && klDraft) keyLinkerCache = { initial: klInitial, draft: klDraft };
  }, [klInitial, klDraft]);

  // Find and read the pad on open (scan + GATT read only, never a write).
  useEffect(() => {
    if (!inTauri || !showBleSection || keyLinkerCache) return;
    let cancelled = false;
    void handleScanBle().then((found) => {
      const pick = pickKeyLinkerCandidate(found);
      if (!cancelled && pick) void handleConnectBle(pick.address);
    });
    return () => {
      cancelled = true;
    };
    // Runs once per opened device on purpose.
  }, [deviceId]);

  const handleApplyKeyLinker = async (patch: KeyLinkerPatch): Promise<void> => {
    if (!klDraft || writesBlocked) return;
    setBusy(true);
    setError(null);
    try {
      const out = await applyKeyLinkerPatch(klDraft.address, patch);
      setKlPrevious(out.previous);
      setKlDraft(structuredClone(out.applied));
      setKlStatus(out.verified ? "verified" : "mismatch");
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRestoreKeyLinker = async (target: KeyLinkerConfig, mode: "restored" | "idle"): Promise<void> => {
    if (writesBlocked) return;
    setBusy(true);
    setError(null);
    try {
      const out = await applyKeyLinkerPatch(target.address, {
        sticks: target.sticks ?? undefined,
        triggers: target.triggers ?? undefined,
        motors: target.motors ?? undefined,
        lights: target.lights ?? undefined,
        remap: target.remap ?? undefined,
      });
      setKlPrevious(out.previous);
      setKlDraft(structuredClone(out.applied));
      setKlStatus(out.verified ? mode : "mismatch");
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleApplyHid = async (patch: HidVendorPatch): Promise<void> => {
    if (!hidPath || writesBlocked) return;
    setBusy(true);
    setError(null);
    try {
      const out = await applyHidVendorPatch(hidPath, patch);
      setHidPrevious(out.previous);
      setHidDraft(structuredClone(out.applied));
      setHidStatus(out.verified ? "verified" : "mismatch");
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRestoreHid = async (target: HidVendorConfig, mode: "restored" | "idle"): Promise<void> => {
    if (!hidPath || writesBlocked) return;
    let payload: HidVendorPatch | null = null;
    if (target.brand === "gameSir") {
      payload = {
        brand: "gameSir",
        patch: {
          activeProfile: target.config.activeProfile,
          gameProfile: target.config.gameProfile,
          lightProfile: target.config.lightProfile,
        },
      };
    } else if (target.brand === "eightBitDo") {
      const slot = target.config.slots[target.config.activeSlot] ?? target.config.slots[0];
      payload = {
        brand: "eightBitDo",
        patch: {
          activeSlot: target.config.activeSlot,
          ledTheme: target.config.ledTheme ?? undefined,
          slot,
        },
      };
    } else if (target.brand === "bigBigWonZkm") {
      payload = {
        brand: "bigBigWonZkm",
        patch: {
          pollingRateHz: target.config.pollingRateHz ?? undefined,
          ledBrightness: target.config.ledBrightness ?? undefined,
          logoColor: target.config.logoColor ?? undefined,
          profile280: target.config.profileWritable ? target.config.profile280 ?? undefined : undefined,
        },
      };
    } else if (target.brand === "flydigi" && target.config.global) {
      payload = {
        brand: "flydigi",
        patch: {
          activeSlot: target.config.activeSlot ?? undefined,
          sleepMinutes: target.config.global.sleepMinutes,
          usbReportRateHz: target.config.global.usbReportRateHz,
          stickAutoAdjust: target.config.global.stickAutoAdjust,
          localMapping: target.config.global.localMapping,
          xinputHome: target.config.global.xinputHome,
        },
      };
    }
    if (!payload) return;
    setBusy(true);
    setError(null);
    try {
      const out = await applyHidVendorPatch(hidPath, payload);
      setHidPrevious(out.previous);
      setHidDraft(structuredClone(out.applied));
      setHidStatus(out.verified ? mode : "mismatch");
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="gpv-root" aria-label={t.header.title}>
      {writesBlocked ? (
        <div className="gpv-banner gpv-banner--danger" role="alert">
          <div className="gpv-banner-title">
            <AlertTriangle size={16} aria-hidden="true" />
            {t.safety.blockedTitle}
          </div>
          <div className="gpv-banner-body">
            {t.safety.blockedHint} ({safety.reasons.join("; ")})
          </div>
        </div>
      ) : null}

      {error ? (
        <div className="gpv-banner gpv-banner--danger" role="alert">
          <div className="gpv-banner-body">{error}</div>
        </div>
      ) : null}

      <div className="hub-card">
        <div className="gpv-toolbar">
          <div>
            <div className="gpv-banner-title">
              <Gamepad2 size={15} aria-hidden="true" />
              {t.header.title}
            </div>
            <div className="hub-control-hint">{t.header.subtitle}</div>
          </div>
          <div className="gpv-actions">
            <button type="button" className="gpv-btn" disabled={!inTauri || scanningHid} onClick={() => void refreshHid()}>
              <RefreshCw size={14} aria-hidden="true" />
              {scanningHid ? t.header.scanning : t.header.refresh}
            </button>
          </div>
        </div>

        {!inTauri ? (
          <div className="hub-control-row">
            <div className="hub-control-hint">{t.ble.previewNote}</div>
          </div>
        ) : null}

        {showBleSection ? (
          <>
            <div className="hub-control-row">
              <div className="hub-control-head">
                <span className="hub-control-title">
                  <Bluetooth size={14} aria-hidden="true" />
                  {t.ble.sectionTitle}
                </span>
                <button
                  type="button"
                  className="gpv-btn"
                  disabled={!inTauri || scanningBle || busy}
                  onClick={() => void handleScanBle()}
                >
                  <Bluetooth size={14} aria-hidden="true" />
                  {scanningBle ? t.ble.scanning : t.ble.scanBtn}
                </button>
              </div>
              <div className="hub-control-hint">{t.ble.hint}</div>
            </div>

            {bleCandidates.length > 0 ? (
              <div className="gpv-ble-list">
                {bleCandidates.map((dev) => (
                  <div key={dev.address} className="gpv-ble-row">
                    <div className="gpv-ble-meta">
                      <span className="gpv-ble-name">
                        {dev.name || "(Unnamed BLE)"}
                        {dev.isZhixuOui ? <span className="gpv-badge">{t.ble.zhixuBadge}</span> : null}
                      </span>
                      <span className="gpv-ble-sub">
                        {dev.address} · {dev.rssi} dBm
                      </span>
                    </div>
                    <button
                      type="button"
                      className="gpv-btn gpv-btn--primary"
                      disabled={busy}
                      onClick={() => void handleConnectBle(dev.address)}
                    >
                      {busy ? t.ble.connecting : t.ble.connectBtn}
                    </button>
                  </div>
                ))}
              </div>
            ) : inTauri && !scanningBle ? (
              <div className="hub-control-row">
                <div className="hub-control-hint">{t.ble.noDevices}</div>
              </div>
            ) : null}
          </>
        ) : null}
      </div>

      {klDraft && klInitial ? (
        <KeyLinkerEditor
          t={t}
          initial={klInitial}
          previous={klPrevious}
          draft={klDraft}
          writesBlocked={writesBlocked}
          busy={busy}
          verifiedState={klStatus}
          onChangeDraft={setKlDraft}
          onApply={(patch) => void handleApplyKeyLinker(patch)}
          onRestorePrevious={() => {
            if (klPrevious) void handleRestoreKeyLinker(klPrevious, "restored");
          }}
          onRevertInitial={() => void handleRestoreKeyLinker(klInitial, "idle")}
          initialTab={initialTab}
        />
      ) : null}

      {hidDraft && hidInitial && hidPath ? (
        <HidVendorEditor
          t={t}
          path={hidPath}
          initial={hidInitial}
          previous={hidPrevious}
          draft={hidDraft}
          writesBlocked={writesBlocked}
          busy={busy}
          verifiedState={hidStatus}
          onChangeDraft={setHidDraft}
          onApply={(patch) => void handleApplyHid(patch)}
          onRestorePrevious={() => {
            if (hidPrevious) void handleRestoreHid(hidPrevious, "restored");
          }}
          onRevertInitial={() => void handleRestoreHid(hidInitial, "idle")}
          onTestRumble={(brand, path) => void testVendorRumble(brand, path, 180, 180, 280)}
        />
      ) : null}
    </section>
  );
}
