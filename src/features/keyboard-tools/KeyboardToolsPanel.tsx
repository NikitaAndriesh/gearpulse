import { useCallback, useEffect, useState, type ReactNode } from "react";
import { errorMessage } from "../../hub/api";
import { useHubT } from "../../hub/i18n";
import type { Notify } from "../../hub/types";
import {
  getRemapConfig,
  listRawMice,
  saveRemapConfig,
  setRemapEnabled,
  subscribeRemapKilled,
} from "./api";
import { KeyTesterTab } from "./KeyTesterTab";
import { RemapRulesTab } from "./RemapRulesTab";
import { ScriptsTab } from "./ScriptsTab";
import { defaultRemapConfig } from "./serialization";
import type { KeyboardView } from "../../device/types";
import { hardwareId, type KeyboardGroup } from "./keyboards";
import { useKeyCapture } from "./useKeyCapture";
import { loadLayout, remember, saveLayout, physicalCode } from "./layout";
import type { InputRemapConfig, RawMouseInfo } from "./types";
import "./keyboard-tools.css";

export type KeyboardToolsTab = "tester" | "remap" | "scripts";

export function KeyboardToolsPanel({
  activeTab,
  initialVidPid = null, initialSourceId, groups, refresh, scanError, keyboard, onSourceChange,
  notify,
}: {
  activeTab: KeyboardToolsTab;
  initialVidPid?: string | null;
  initialSourceId?: string;
  onSourceChange: (id: string) => void;
  groups: KeyboardGroup[];
  refresh: () => void;
  scanError: string | null;
  keyboard: KeyboardView | null;
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const kt = t.keyboardTools;

  const selected = initialSourceId ? groups.find(group => group.id === initialSourceId)
    : initialVidPid ? groups.find(group => group.vidPid === initialVidPid) : groups[0];
  const selectedVidPid = selected?.vidPid ?? initialVidPid;
  const activeKeyboard = keyboard && hardwareId(keyboard.vendorId, keyboard.productId) === selectedVidPid
    ? keyboard : null;
  // Use the same read-only stream while editing rules. Keep only distinct key identities.
  useKeyCapture(activeTab === "remap", selected, event => {
    if (!selectedVidPid || !event.isDown || event.isRepeat) return;
    const state = loadLayout(selectedVidPid);
    const next = remember(state, physicalCode(event.vk, event.scanCode, event.extended));
    if (state !== next) saveLayout(selectedVidPid, next);
  });

  const [draft, setDraft] = useState<InputRemapConfig>(() => defaultRemapConfig());
  const [saved, setSaved] = useState<InputRemapConfig>(() => defaultRemapConfig());
  const [rawMice, setRawMice] = useState<RawMouseInfo[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let alive = true;
    void getRemapConfig()
      .then((cfg) => {
        if (alive) {
          setDraft(cfg);
          setSaved(cfg);
        }
      })
      .catch((err: unknown) => {
        if (alive) notify("error", errorMessage(err));
      });
    void listRawMice()
      .then((list) => {
        if (alive) setRawMice(list);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [notify]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void subscribeRemapKilled(() => {
      if (disposed) return;
      setDraft((cur) => ({ ...cur, enabled: false }));
      setSaved((cur) => ({ ...cur, enabled: false }));
      notify("info", kt.killedToast);
    })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [notify, kt.killedToast]);

  const handleSave = useCallback((): void => {
    setBusy(true);
    void saveRemapConfig(draft)
      .then((res) => {
        setDraft(res);
        setSaved(res);
        notify("success", kt.savedToast);
      })
      .catch((err: unknown) => notify("error", errorMessage(err)))
      .finally(() => setBusy(false));
  }, [draft, notify, kt.savedToast]);

  const handleToggleEnabled = useCallback(
    (enabled: boolean): void => {
      setBusy(true);
      void setRemapEnabled(enabled)
        .then((status) => {
          setDraft((cur) => ({ ...cur, enabled: status.enabled }));
          setSaved((cur) => ({ ...cur, enabled: status.enabled }));
          notify("success", status.enabled ? kt.remapEnabledToast : kt.remapDisabledToast);
        })
        .catch((err: unknown) => notify("error", errorMessage(err)))
        .finally(() => setBusy(false));
    },
    [notify, kt.remapEnabledToast, kt.remapDisabledToast],
  );

  const handleRevert = useCallback((): void => {
    setDraft(saved);
  }, [saved]);

  return (
    <div className="hub-page is-detail kt-panel">
      {activeTab === "tester" ? (
        <KeyTesterTab
          selectedVidPid={selectedVidPid}
          key={selected?.id ?? "disconnected"}
          source={selected}
          devices={groups}
          onSelect={onSourceChange}
          refreshDevices={refresh}
          scanError={scanError}
          keyboard={activeKeyboard}
        />
      ) : activeTab === "remap" ? (
        <RemapRulesTab
          config={draft}
          savedConfig={saved}
          rawKeyboards={groups}
          rawMice={rawMice}
          selectedVidPid={selectedVidPid}
          busy={busy}
          onChangeDraft={setDraft}
          onSave={handleSave}
          onToggleEnabled={handleToggleEnabled}
          onRevert={handleRevert}
          notify={notify}
        />
      ) : (
        <ScriptsTab
          config={draft}
          savedConfig={saved}
          selectedVidPid={selectedVidPid}
          busy={busy}
          onChangeDraft={setDraft}
          onSave={handleSave}
          onRevert={handleRevert}
        />
      )}
    </div>
  );
}
