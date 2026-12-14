import { Play, Plus, RotateCcw, Save, Terminal, Trash2 } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useHubT } from "../../hub/i18n";
import { testRhaiScript } from "./api";
import { EXAMPLE_SCRIPTS } from "./serialization";
import type { InputRemapConfig, RemapScript, ScriptTestResult } from "./types";

export function ScriptsTab({
  config,
  savedConfig,
  selectedVidPid,
  busy,
  onChangeDraft,
  onSave,
  onRevert,
}: {
  config: InputRemapConfig;
  savedConfig: InputRemapConfig;
  selectedVidPid: string | null;
  busy: boolean;
  onChangeDraft: (next: InputRemapConfig) => void;
  onSave: () => void;
  onRevert: () => void;
}): ReactNode {
  const t = useHubT();
  const kt = t.keyboardTools;

  const [selectedId, setSelectedId] = useState<string | null>(() => config.scripts[0]?.id ?? null);
  const [simApp, setSimApp] = useState("code.exe");
  const [simDevice, setSimDevice] = useState(() => selectedVidPid ?? "");
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<ScriptTestResult | null>(null);

  useEffect(() => {
    if (selectedVidPid) setSimDevice(selectedVidPid);
  }, [selectedVidPid]);

  useEffect(() => {
    if (config.scripts.length === 0) {
      setSelectedId(null);
    } else if (!config.scripts.some((s) => s.id === selectedId)) {
      setSelectedId(config.scripts[0]?.id ?? null);
    }
  }, [config.scripts, selectedId]);

  // Keep stored user names and descriptions intact when changing the UI language.
  const localized = (script: RemapScript): RemapScript => {
    const index = EXAMPLE_SCRIPTS.findIndex(example => example.id === script.id);
    const example = EXAMPLE_SCRIPTS[index];
    if (!example) return script;
    return {
      ...script,
      name: script.name === example.name ? kt.templateNames[index] ?? script.name : script.name,
      description: script.description === example.description ? kt.templateHints[index] ?? script.description : script.description,
    };
  };
  const scripts = config.scripts.map(localized);
  const activeScript = scripts.find((s) => s.id === selectedId) ?? null;

  const dirty = JSON.stringify(config.scripts) !== JSON.stringify(savedConfig.scripts);

  const updateScript = (patch: Partial<RemapScript>): void => {
    if (!activeScript) return;
    onChangeDraft({
      ...config,
      scripts: config.scripts.map((s) => (s.id === activeScript.id ? { ...s, ...patch } : s)),
    });
  };

  const addScript = (template?: RemapScript): void => {
    const id = `script-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 5)}`;
    const next: RemapScript = template
      ? {
          id,
          name: template.name,
          description: template.description,
          code: template.code,
        }
      : {
          id,
          name: `${kt.scriptDefault} ${config.scripts.length + 1}`,
          description: "",
          code: 'log("Hello from Rhai");\ntap("F13");\n',
        };
    onChangeDraft({
      ...config,
      scripts: [...config.scripts, next],
    });
    setSelectedId(id);
    setTestResult(null);
  };

  const deleteScript = (id: string): void => {
    onChangeDraft({
      ...config,
      scripts: config.scripts.filter((s) => s.id !== id),
    });
    setTestResult(null);
  };

  const runDryTest = (): void => {
    if (!activeScript || testing) return;
    setTesting(true);
    void testRhaiScript(activeScript.code, simApp, simDevice)
      .then((res) => setTestResult(res))
      .catch((err: unknown) =>
        setTestResult({
          ok: false,
          error: err instanceof Error ? err.message : String(err),
          actions: [],
          logs: [],
          elapsedMs: 0,
        }),
      )
      .finally(() => setTesting(false));
  };

  return (
    <div className="kt-stack">
      <section className="hub-card">
        <header className="hub-card-head">
          <div>
            <h2 className="hub-card-title">{kt.scriptsTitle}</h2>
            <p className="hub-card-meta">{kt.scriptsSubtitle}</p>
          </div>
        </header>

        <div className="kt-examples-bar">
          <span className="kt-muted">{kt.starterExamples}:</span>
          {EXAMPLE_SCRIPTS.map((ex,i) => (
            <button
              key={ex.id}
              type="button"
              className="om-btn is-sm is-ghost"
              onClick={() => addScript(localized(ex))}
            >
              + {kt.templateNames[i] ?? ex.name}
            </button>
          ))}
        </div>
        <details className="kt-details">
          <summary>{kt.details}</summary>
          <p>{kt.scriptDetails} {kt.sandboxLimitsBadge}</p>
          <p>{kt.scriptApiHint}</p>
        </details>
      </section>

      <div className="kt-remap-layout">
        <section className="hub-card kt-profile-sidebar">
          <header className="hub-card-head">
            <div>
              <h3 className="hub-card-title">{kt.scriptsListTitle}</h3>
              <p className="hub-card-meta">{kt.scriptsListMeta}</p>
            </div>
            <button
              type="button"
              className="om-btn is-sm is-primary"
              onClick={() => addScript()}
            >
              <Plus size={13} aria-hidden="true" />
              {kt.newScript}
            </button>
          </header>

          {config.scripts.length === 0 ? (
            <p className="kt-empty-note">{kt.noScripts}</p>
          ) : (
            <ul className="kt-profile-list">
              {scripts.map((script) => (
                <li
                  key={script.id}
                  className={`kt-profile-item${script.id === activeScript?.id ? " is-active" : ""}`}
                >
                  <button
                    type="button"
                    className="kt-profile-select"
                    onClick={() => {
                      setSelectedId(script.id);
                      setTestResult(null);
                    }}
                  >
                    <strong>{script.name}</strong>
                    <span className="kt-muted">{script.description}</span>
                  </button>
                  <button
                    type="button"
                    className="om-btn is-sm is-ghost"
                    aria-label={kt.deleteScript}
                    onClick={() => deleteScript(script.id)}
                  >
                    <Trash2 size={13} aria-hidden="true" />
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>

        <section className="hub-card kt-rules-editor">
          {!activeScript ? (
            <p className="kt-empty-note">{kt.selectScriptPrompt}</p>
          ) : (
            <>
              <header className="hub-card-head">
                <div>
                  <h3 className="hub-card-title">{activeScript.name}</h3>
                  <p className="hub-card-meta">{kt.scriptHint}</p>
                </div>
                <button
                  type="button"
                  className="om-btn is-sm is-primary"
                  disabled={testing}
                  onClick={runDryTest}
                >
                  <Play size={13} aria-hidden="true" />
                  {testing ? kt.testingScript : kt.testScript}
                </button>
              </header>

              <div className="kt-scope-grid kt-script-fields">
                <label className="kt-field">
                  <span>{kt.scriptName}</span>
                  <input
                    type="text"
                    value={activeScript.name}
                    onChange={(e) => updateScript({ name: e.currentTarget.value })}
                  />
                </label>
                <label className="kt-field">
                  <span>{kt.scriptDesc}</span>
                  <input
                    type="text"
                    value={activeScript.description}
                    onChange={(e) => updateScript({ description: e.currentTarget.value })}
                  />
                </label>
              </div>

              <div className="kt-code-wrap">
                <textarea
                  className="kt-code-editor"
                  spellcheck={false}
                  aria-label={kt.scriptCodeAria}
                  value={activeScript.code}
                  onInput={(e) => updateScript({ code: e.currentTarget.value })}
                />
              </div>

              <div className="kt-dryrun-bar">
                <label className="kt-inline-field">
                  <span>{kt.simApp}</span>
                  <input
                    type="text"
                    value={simApp}
                    onChange={(e) => setSimApp(e.currentTarget.value)}
                  />
                </label>
                <label className="kt-inline-field">
                  <span>{kt.simKeyboard}</span>
                  <input
                    type="text"
                    value={simDevice}
                    onChange={(e) => setSimDevice(e.currentTarget.value)}
                  />
                </label>
              </div>

              {testResult ? (
                <div className={`kt-test-output${testResult.ok ? " is-ok" : " is-err"}`}>
                  <div className="kt-test-output-head">
                    <span>
                      <Terminal size={13} aria-hidden="true" />{" "}
                      {testResult.ok ? kt.dryRunOk(testResult.elapsedMs) : kt.dryRunErr}
                    </span>
                  </div>
                  {testResult.error ? <pre className="kt-pre">{testResult.error}</pre> : null}
                  {testResult.logs.length > 0 ? (
                    <div className="kt-test-section">
                      <strong>{kt.scriptLogs}:</strong>
                      <pre className="kt-pre">{testResult.logs.join("\n")}</pre>
                    </div>
                  ) : null}
                  {testResult.actions.length > 0 ? (
                    <div className="kt-test-section">
                      <strong>{kt.simulatedActions}:</strong>
                      <pre className="kt-pre">{testResult.actions.join("  |  ")}</pre>
                    </div>
                  ) : null}
                </div>
              ) : null}
            </>
          )}
        </section>
      </div>

      <div className="kt-save-bar">
        <span className="kt-muted">{dirty ? kt.unsavedChanges : kt.allSaved}</span>
        <div className="kt-head-actions">
          <button
            type="button"
            className="om-btn is-sm is-ghost"
            disabled={!dirty || busy}
            onClick={onRevert}
          >
            <RotateCcw size={13} aria-hidden="true" />
            {t.common.revert}
          </button>
          <button
            type="button"
            className="om-btn is-sm is-primary"
            disabled={!dirty || busy}
            onClick={onSave}
          >
            <Save size={13} aria-hidden="true" />
            {busy ? t.common.saving : kt.saveScripts}
          </button>
        </div>
      </div>
    </div>
  );
}
