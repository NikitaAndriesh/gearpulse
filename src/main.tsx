import { createRoot } from "react-dom/client";
import "./platform/analytics";
import "./styles/index.css";
import "./hub/hub.css";
import { installTauriHid } from "./bridge/tauri-hid";
import { ensureDisplayLocale } from "./i18n/index";
import { start } from "./device/controller";
import { initialUiLocale } from "./shared/ui-locale";
import { HubShell } from "./hub/HubShell";
import { WidgetOverlay } from "./hub/WidgetOverlay";
import { TaskbarFlyout } from "./widget/TaskbarFlyout";
import { TaskbarPanel } from "./widget/TaskbarPanel";

const controlApp = document.querySelector<HTMLDivElement>("#control-app");

if (!controlApp) {
  throw new Error("Mouse-Head Hub could not find the control application root.");
}

const root = createRoot(controlApp);

// The floating battery widget and taskbar popups are secondary frameless
// windows over the same bundle. They render only their compact views: no
// OpenMouse controller, no hub shell.
const hash = window.location.hash;
if (hash === "#widget") {
  document.body.classList.add("is-widget");
  document.documentElement.classList.add("is-widget");
  root.render(<WidgetOverlay />);
} else if (hash === "#flyout") {
  document.body.classList.add("is-taskbar-popup");
  document.documentElement.classList.add("is-taskbar-popup");
  root.render(<TaskbarFlyout />);
} else if (hash === "#panel") {
  document.body.classList.add("is-taskbar-popup");
  document.documentElement.classList.add("is-taskbar-popup");
  root.render(<TaskbarPanel />);
} else {
  // The HID bridge must be in place before OpenMouse's controller starts, so the
  // embedded workspace enumerates devices through Tauri instead of WebHID.
  void (async (): Promise<void> => {
    try {
      await installTauriHid();
    } catch (error: unknown) {
      console.error("Tauri HID bridge unavailable:", error);
    }
    await ensureDisplayLocale(initialUiLocale());
    start();
    root.render(<HubShell />);
  })();
}
