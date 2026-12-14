/*
 * ZMK Studio RPC client over `ZmkTransport` (USB CDC-ACM serial / BLE GATT).
 *
 * Protocol references:
 * - zmkfirmware/zmk-studio-messages (https://github.com/zmkfirmware/zmk-studio-messages, Apache-2.0)
 * - zmkfirmware/zmk-studio (https://github.com/zmkfirmware/zmk-studio, Apache-2.0)
 * - GearPulse host license: AGPL-3.0-or-later
 */

import {
  decodeZmkStudioResponse,
  encodeZmkStudioRequest,
  type ZmkBehaviorBinding,
  type ZmkBehaviorDetails,
  type ZmkBehaviorsRequest,
  type ZmkCoreRequest,
  type ZmkDeviceInfo,
  type ZmkKeymap,
  type ZmkKeymapRequest,
  type ZmkLockState,
  type ZmkMetaError,
  type ZmkPhysicalLayouts,
  type ZmkStudioNotification,
  type ZmkStudioSubsystemResponse,
} from "./zmk-protobuf.ts";
import type { ZmkTransport } from "./zmk-transport.ts";

const DEFAULT_RPC_TIMEOUT_MS = 4000;

export class ZmkStudioRpcError extends Error {
  readonly code: ZmkMetaError;

  constructor(code: ZmkMetaError, message?: string) {
    super(message ?? `ZMK Studio RPC error: ${code}`);
    this.name = "ZmkStudioRpcError";
    this.code = code;
  }
}

export interface ZmkStudioWorkspace {
  deviceInfo: ZmkDeviceInfo;
  lockState: ZmkLockState;
  physicalLayouts: ZmkPhysicalLayouts;
  keymap: ZmkKeymap;
  behaviors: readonly ZmkBehaviorDetails[];
  hasUnsavedChanges: boolean;
}

interface PendingRpc {
  resolve: (response: ZmkStudioSubsystemResponse) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

export class ZmkStudioClient {
  readonly transport: ZmkTransport;
  private nextRequestId = 1;
  private readonly pending = new Map<number, PendingRpc>();
  private readonly notificationListeners = new Set<(notification: ZmkStudioNotification) => void>();
  private unsubFrame: (() => void) | null = null;
  private unsubDisconnect: (() => void) | null = null;
  private readonly timeoutMs: number;
  private opened = false;
  private openPromise: Promise<void> | null = null;

  constructor(transport: ZmkTransport, options: { timeoutMs?: number } = {}) {
    this.transport = transport;
    this.timeoutMs = options.timeoutMs ?? DEFAULT_RPC_TIMEOUT_MS;
  }

  async open(): Promise<void> {
    if (this.opened) return;
    if (this.openPromise) return this.openPromise;
    this.openPromise = (async () => {
      this.unsubFrame ??= this.transport.onFrame((payload) => this.handleFrame(payload));
      this.unsubDisconnect ??= this.transport.onDisconnect(() => this.rejectAllPending("ZMK device disconnected."));
      await this.transport.open();
      this.opened = true;
    })().finally(() => {
      this.openPromise = null;
    });
    return this.openPromise;
  }

  async close(): Promise<void> {
    this.opened = false;
    this.rejectAllPending("ZMK Studio session closed.");
    this.unsubFrame?.();
    this.unsubFrame = null;
    this.unsubDisconnect?.();
    this.unsubDisconnect = null;
    await this.transport.close();
  }

  onNotification(listener: (notification: ZmkStudioNotification) => void): () => void {
    this.notificationListeners.add(listener);
    return () => this.notificationListeners.delete(listener);
  }

  private rejectAllPending(reason: string): void {
    for (const [id, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(new Error(reason));
      this.pending.delete(id);
    }
  }

  private handleFrame(payload: Uint8Array): void {
    let decoded;
    try {
      decoded = decodeZmkStudioResponse(payload);
    } catch {
      return;
    }
    if (decoded.type === "notification") {
      for (const listener of this.notificationListeners) {
        listener(decoded.notification);
      }
      return;
    }
    const entry = this.pending.get(decoded.requestId);
    if (!entry) return;
    clearTimeout(entry.timer);
    this.pending.delete(decoded.requestId);
    if (decoded.payload.subsystem === "meta") {
      const meta = decoded.payload.meta;
      if (meta.kind === "simpleError") {
        entry.reject(new ZmkStudioRpcError(meta.error));
      } else {
        entry.reject(new Error("ZMK device returned no_response."));
      }
      return;
    }
    entry.resolve(decoded.payload);
  }

  private async call(
    subsystem:
      | { subsystem: "core"; core: ZmkCoreRequest }
      | { subsystem: "behaviors"; behaviors: ZmkBehaviorsRequest }
      | { subsystem: "keymap"; keymap: ZmkKeymapRequest },
  ): Promise<ZmkStudioSubsystemResponse> {
    await this.open();
    const requestId = this.nextRequestId;
    this.nextRequestId = (this.nextRequestId + 1) >>> 0 || 1;
    const encoded = encodeZmkStudioRequest({ requestId, subsystem });

    return new Promise<ZmkStudioSubsystemResponse>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(requestId);
        reject(new Error(`ZMK Studio RPC ${subsystem.subsystem} request #${requestId} timed out.`));
      }, this.timeoutMs);

      this.pending.set(requestId, { resolve, reject, timer });
      this.transport.send(encoded).catch((error: unknown) => {
        const current = this.pending.get(requestId);
        if (!current) return;
        clearTimeout(current.timer);
        this.pending.delete(requestId);
        reject(error instanceof Error ? error : new Error(String(error)));
      });
    });
  }

  async getDeviceInfo(): Promise<ZmkDeviceInfo> {
    const res = await this.call({ subsystem: "core", core: { kind: "getDeviceInfo" } });
    if (res.subsystem !== "core" || res.core.kind !== "getDeviceInfo") {
      throw new Error("Unexpected response to getDeviceInfo.");
    }
    return res.core.info;
  }

  async getLockState(): Promise<ZmkLockState> {
    const res = await this.call({ subsystem: "core", core: { kind: "getLockState" } });
    if (res.subsystem !== "core" || res.core.kind !== "getLockState") {
      throw new Error("Unexpected response to getLockState.");
    }
    return res.core.state;
  }

  async lock(): Promise<void> {
    await this.call({ subsystem: "core", core: { kind: "lock" } });
  }

  async listAllBehaviors(): Promise<number[]> {
    const res = await this.call({ subsystem: "behaviors", behaviors: { kind: "listAllBehaviors" } });
    if (res.subsystem !== "behaviors" || res.behaviors.kind !== "listAllBehaviors") {
      throw new Error("Unexpected response to listAllBehaviors.");
    }
    return res.behaviors.behaviors;
  }

  async getBehaviorDetails(behaviorId: number): Promise<ZmkBehaviorDetails> {
    const res = await this.call({
      subsystem: "behaviors",
      behaviors: { kind: "getBehaviorDetails", behaviorId },
    });
    if (res.subsystem !== "behaviors" || res.behaviors.kind !== "getBehaviorDetails") {
      throw new Error("Unexpected response to getBehaviorDetails.");
    }
    return res.behaviors.details;
  }

  async getPhysicalLayouts(): Promise<ZmkPhysicalLayouts> {
    const res = await this.call({ subsystem: "keymap", keymap: { kind: "getPhysicalLayouts" } });
    if (res.subsystem !== "keymap" || res.keymap.kind !== "getPhysicalLayouts") {
      throw new Error("Unexpected response to getPhysicalLayouts.");
    }
    return res.keymap.layouts;
  }

  async setActivePhysicalLayout(layoutIndex: number): Promise<ZmkKeymap> {
    const res = await this.call({
      subsystem: "keymap",
      keymap: { kind: "setActivePhysicalLayout", layoutIndex },
    });
    if (res.subsystem !== "keymap" || res.keymap.kind !== "setActivePhysicalLayout") {
      throw new Error("Unexpected response to setActivePhysicalLayout.");
    }
    if (!res.keymap.ok) {
      throw new Error(`Failed to set physical layout (error ${res.keymap.code}).`);
    }
    return res.keymap.keymap;
  }

  async getKeymap(): Promise<ZmkKeymap> {
    const res = await this.call({ subsystem: "keymap", keymap: { kind: "getKeymap" } });
    if (res.subsystem !== "keymap" || res.keymap.kind !== "getKeymap") {
      throw new Error("Unexpected response to getKeymap.");
    }
    return res.keymap.keymap;
  }

  async setLayerBinding(layerId: number, keyPosition: number, binding: ZmkBehaviorBinding): Promise<void> {
    const res = await this.call({
      subsystem: "keymap",
      keymap: { kind: "setLayerBinding", layerId, keyPosition, binding },
    });
    if (res.subsystem !== "keymap" || res.keymap.kind !== "setLayerBinding") {
      throw new Error("Unexpected response to setLayerBinding.");
    }
    if (res.keymap.status !== "OK") {
      throw new Error(`Failed to set layer binding: ${res.keymap.status}`);
    }
  }

  async checkUnsavedChanges(): Promise<boolean> {
    const res = await this.call({ subsystem: "keymap", keymap: { kind: "checkUnsavedChanges" } });
    if (res.subsystem !== "keymap" || res.keymap.kind !== "checkUnsavedChanges") {
      throw new Error("Unexpected response to checkUnsavedChanges.");
    }
    return res.keymap.hasUnsavedChanges;
  }

  async saveChanges(): Promise<void> {
    const res = await this.call({ subsystem: "keymap", keymap: { kind: "saveChanges" } });
    if (res.subsystem !== "keymap" || res.keymap.kind !== "saveChanges") {
      throw new Error("Unexpected response to saveChanges.");
    }
    if (!res.keymap.ok) {
      throw new Error(`Failed to save ZMK keymap: ${res.keymap.error}`);
    }
  }

  async discardChanges(): Promise<boolean> {
    const res = await this.call({ subsystem: "keymap", keymap: { kind: "discardChanges" } });
    if (res.subsystem !== "keymap" || res.keymap.kind !== "discardChanges") {
      throw new Error("Unexpected response to discardChanges.");
    }
    return res.keymap.ok;
  }

  async loadWorkspace(): Promise<ZmkStudioWorkspace> {
    const [deviceInfo, lockState, physicalLayouts, behaviorIds] = await Promise.all([
      this.getDeviceInfo(),
      this.getLockState(),
      this.getPhysicalLayouts(),
      this.listAllBehaviors(),
    ]);
    const behaviors: ZmkBehaviorDetails[] = [];
    for (const id of behaviorIds) {
      behaviors.push(await this.getBehaviorDetails(id));
    }
    let keymap: ZmkKeymap = { layers: [], availableLayers: 0, maxLayerNameLength: 0 };
    let hasUnsavedChanges = false;
    if (lockState === "unlocked") {
      keymap = await this.getKeymap();
      hasUnsavedChanges = await this.checkUnsavedChanges();
    }
    return {
      deviceInfo,
      lockState,
      physicalLayouts,
      keymap,
      behaviors,
      hasUnsavedChanges,
    };
  }
}
