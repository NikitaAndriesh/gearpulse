import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { installBridgeHidTransport, type BridgeTransport } from "../features/bridge/bridge-hid";

class TauriBridgeTransport implements BridgeTransport {
  onMessage: BridgeTransport["onMessage"] = null;
  onClose: BridgeTransport["onClose"] = null;

  #unlisten: UnlistenFn | null = null;
  #closed = false;
  #deviceCommands = new Map<string, Promise<void>>();

  async subscribe(): Promise<void> {
    this.#unlisten = await listen<string>("hid-bridge-event", ({ payload }) => {
      if (this.#closed) return;
      let frame = payload;
      try {
        const event = JSON.parse(payload) as { type?: string } | null;
        if (event?.type === "inputReport") {
          frame = JSON.stringify({ ...event, type: "inputreport" });
        }
      } catch {
        // The shared bridge client reports malformed frames.
      }
      this.onMessage?.(frame);
    });
    window.addEventListener("pagehide", this.#onPageHide);
  }

  send(frame: string): void {
    if (this.#closed) throw new Error("Tauri HID bridge is closed.");
    const { id, device } = JSON.parse(frame) as { id: number; device?: string };
    const send = async (): Promise<void> => {
      if (this.#closed) return;
      let reply: string;
      try {
        reply = await invoke<string>("hid_bridge_command", { frame });
      } catch (error) {
        reply = JSON.stringify({ id, ok: false, error: error instanceof Error ? error.message : String(error) });
      }
      if (!this.#closed) this.onMessage?.(reply);
    };

    if (device === undefined) {
      void send();
      return;
    }

    // Match the socket's command order for each device, including listener
    // changes that the shared bridge submits without awaiting their replies.
    const pending = (this.#deviceCommands.get(device) ?? Promise.resolve()).then(send);
    this.#deviceCommands.set(device, pending);
    void pending.finally(() => {
      if (this.#deviceCommands.get(device) === pending) this.#deviceCommands.delete(device);
    });
  }

  close(): void {
    if (this.#closed) return;
    this.#closed = true;
    window.removeEventListener("pagehide", this.#onPageHide);
    this.#deviceCommands.clear();
    const unlisten = this.#unlisten;
    this.#unlisten = null;
    if (unlisten) void Promise.resolve().then(unlisten).catch(() => undefined);
    this.onClose?.();
  }

  #onPageHide = (event: PageTransitionEvent): void => {
    if (!event.persisted) this.close();
  };
}

let installation: Promise<boolean> | null = null;

export async function installTauriHid(): Promise<boolean> {
  if (typeof window === "undefined" || !("__TAURI_INTERNALS__" in window)) {
    return Boolean(typeof navigator !== "undefined" && navigator.hid);
  }
  installation ??= install();
  return installation;
}

async function install(): Promise<boolean> {
  const transport = new TauriBridgeTransport();
  try {
    await transport.subscribe();
    installBridgeHidTransport(transport);
    return true;
  } catch {
    transport.close();
    installation = null;
    return false;
  }
}
