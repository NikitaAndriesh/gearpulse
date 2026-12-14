import { useCallback, useEffect, useState, type ReactNode } from "react";
import { errorMessage } from "../../hub/api";
import { useHubT } from "../../hub/i18n";
import type { Notify } from "../../hub/types";
import {
  getRemapConfig,
  listRawKeyboards,
  listRawMice,
  saveRemapConfig,
  setRemapEnabled,
  subscribeRemapKilled,
} from "./api";
import { RemapRulesTab } from "./RemapRulesTab";
import { groupKeyboards, type KeyboardGroup } from "./keyboards";
import { defaultRemapConfig } from "./serialization";
import type { InputRemapConfig, RawMouseInfo } from "./types";
import "./keyboard-tools.css";

export function MacrosHotkeysView({
  initialVidPid = null,
  notify,
}: {
  initialVidPid?: string | null;
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const kt = t.keyboardTools;

  const [draft, setDraft] = useState<InputRemapConfig>(() => defaultRemapConfig());
  const [saved, setSaved] = useState<InputRemapConfig>(() => defaultRemapConfig());
  const [rawKeyboards, setRawKeyboards] = useState<KeyboardGroup[]>([]);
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
    void listRawKeyboards()
      .then((list) => {
        if (alive) setRawKeyboards(groupKeyboards(list));
      })
      .catch(() => {});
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
    <div className="kt-panel kt-embedded-macros">
      <RemapRulesTab
        config={draft}
        savedConfig={saved}
        rawKeyboards={rawKeyboards}
        rawMice={rawMice}
        selectedVidPid={initialVidPid}
        busy={busy}
        onChangeDraft={setDraft}
        onSave={handleSave}
        onToggleEnabled={handleToggleEnabled}
        onRevert={handleRevert}
        notify={notify}
      />
    </div>
  );
}
