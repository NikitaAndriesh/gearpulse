/*
 * Raw HID transport client for Vial-enabled QMK keyboards (usage page 0xFF60, usage 0x61).
 *
 * Protocol specification references:
 * - vial-kb/vial-gui (https://github.com/vial-kb/vial-gui, GPL-2.0-or-later)
 * - vial-kb/vial-qmk (https://github.com/vial-kb/vial-qmk, GPL-2.0-or-later)
 * - GearPulse host license: AGPL-3.0-or-later
 */

import { VIA_REPORT_ID, type ViaDefinition } from "@openmouse/keyboard-protocol/via";
import {
  decodeVialAltRepeatKey,
  decodeVialCombo,
  decodeVialDefinition,
  decodeVialDynamicCounts,
  decodeVialEncoder,
  decodeVialKeyboardId,
  decodeVialKeyOverride,
  decodeVialSize,
  decodeVialTapDance,
  decodeVialUnlockPoll,
  decodeVialUnlockStatus,
  encodeVialGetAltRepeatKey,
  encodeVialGetCombo,
  encodeVialGetDefinition,
  encodeVialGetDynamicCounts,
  encodeVialGetEncoder,
  encodeVialGetKeyboardId,
  encodeVialGetKeyOverride,
  encodeVialGetSize,
  encodeVialGetTapDance,
  encodeVialGetUnlockStatus,
  encodeVialLock,
  encodeVialSetAltRepeatKey,
  encodeVialSetCombo,
  encodeVialSetEncoder,
  encodeVialSetKeyOverride,
  encodeVialSetTapDance,
  encodeVialUnlockPoll,
  encodeVialUnlockStart,
  VIAL_PROTOCOL_DYNAMIC,
  VIAL_REPORT_LENGTH,
  type VialAltRepeatKeyEntry,
  type VialComboEntry,
  type VialDynamicCounts,
  type VialKeyboardIdentity,
  type VialKeyOverrideEntry,
  type VialRawDefinition,
  type VialTapDanceEntry,
  type VialUnlockPollResult,
  type VialUnlockStatus,
} from "./vial-protocol.ts";

const REPLY_TIMEOUT_MS = 1500;

export type VialRawExchange = (request: Uint8Array<ArrayBuffer>) => Promise<Uint8Array>;

export interface VialDefinitionReadResult {
  definition: ViaDefinition;
  raw: VialRawDefinition;
  encoderCount: number;
}

export class VialHidClient {
  readonly device: HIDDevice;
  private readonly exchangeOverride?: VialRawExchange;
  private queue: Promise<unknown> = Promise.resolve();

  constructor(device: HIDDevice, options: { exchange?: VialRawExchange } = {}) {
    this.device = device;
    this.exchangeOverride = options.exchange;
  }

  private serialized<T>(operation: () => Promise<T>): Promise<T> {
    const next = this.queue.then(operation);
    this.queue = next.catch(() => undefined);
    return next;
  }

  private async exchange(request: Uint8Array<ArrayBuffer>): Promise<Uint8Array> {
    if (this.exchangeOverride) {
      return this.exchangeOverride(request);
    }
    if (!this.device.opened) {
      await this.device.open();
    }
    return new Promise<Uint8Array>((resolve, reject) => {
      let settled = false;
      let timer: ReturnType<typeof setTimeout> | undefined;

      const cleanup = (): void => {
        if (timer !== undefined) clearTimeout(timer);
        this.device.removeEventListener("inputreport", onReport);
      };

      const onReport = (event: HIDInputReportEvent): void => {
        if (event.device !== this.device || settled) return;
        settled = true;
        cleanup();
        const frame = new Uint8Array(
          event.data.buffer,
          event.data.byteOffset,
          event.data.byteLength,
        ).slice();
        resolve(frame);
      };

      this.device.addEventListener("inputreport", onReport);
      timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        cleanup();
        reject(new Error(`Keyboard did not answer Vial command 0x${request[1]?.toString(16) ?? "00"}.`));
      }, REPLY_TIMEOUT_MS);

      this.device.sendReport(VIA_REPORT_ID, request).catch((error: unknown) => {
        if (settled) return;
        settled = true;
        cleanup();
        reject(error);
      });
    });
  }

  /** Probes whether this 0xFF60:0x0061 device implements Vial; returns `null` for plain VIA boards. */
  probeKeyboardId(): Promise<VialKeyboardIdentity | null> {
    return this.serialized(async () => {
      try {
        const reply = await this.exchange(encodeVialGetKeyboardId());
        return decodeVialKeyboardId(reply);
      } catch {
        return null;
      }
    });
  }

  readDefinition(deviceInfo?: { vendorId: number; productId: number; productName?: string }): Promise<VialDefinitionReadResult> {
    return this.serialized(async () => {
      const size = decodeVialSize(await this.exchange(encodeVialGetSize()));
      const compressed = new Uint8Array(size);
      let offset = 0;
      let block = 0;
      while (offset < size) {
        const chunk = await this.exchange(encodeVialGetDefinition(block));
        const take = Math.min(VIAL_REPORT_LENGTH, size - offset);
        compressed.set(chunk.subarray(0, take), offset);
        offset += take;
        block += 1;
      }
      return decodeVialDefinition(compressed, {
        vendorId: deviceInfo?.vendorId ?? this.device.vendorId,
        productId: deviceInfo?.productId ?? this.device.productId,
        productName: deviceInfo?.productName ?? this.device.productName,
      });
    });
  }

  getUnlockStatus(): Promise<VialUnlockStatus> {
    return this.serialized(async () => decodeVialUnlockStatus(await this.exchange(encodeVialGetUnlockStatus())));
  }

  unlockStart(): Promise<void> {
    return this.serialized(async () => {
      await this.exchange(encodeVialUnlockStart());
    });
  }

  unlockPoll(): Promise<VialUnlockPollResult> {
    return this.serialized(async () => decodeVialUnlockPoll(await this.exchange(encodeVialUnlockPoll())));
  }

  lock(): Promise<void> {
    return this.serialized(async () => {
      await this.exchange(encodeVialLock());
    });
  }

  getEncoder(layer: number, index: number): Promise<[number, number]> {
    return this.serialized(async () => decodeVialEncoder(await this.exchange(encodeVialGetEncoder(layer, index))));
  }

  setEncoder(layer: number, index: number, clockwise: boolean, keycode: number): Promise<[number, number]> {
    return this.serialized(async () => {
      await this.exchange(encodeVialSetEncoder(layer, index, clockwise, keycode));
      return decodeVialEncoder(await this.exchange(encodeVialGetEncoder(layer, index)));
    });
  }

  getDynamicCounts(vialProtocol: number): Promise<VialDynamicCounts> {
    return this.serialized(async () => {
      if (vialProtocol < VIAL_PROTOCOL_DYNAMIC) {
        return {
          tapDanceCount: 0,
          comboCount: 0,
          keyOverrideCount: 0,
          altRepeatKeyCount: 0,
          features: {
            capsWord: false,
            layerLock: false,
            persistentDefaultLayer: false,
            repeatKey: false,
          },
        };
      }
      return decodeVialDynamicCounts(await this.exchange(encodeVialGetDynamicCounts()), vialProtocol);
    });
  }

  readTapDances(count: number): Promise<VialTapDanceEntry[]> {
    return this.serialized(async () => {
      const entries: VialTapDanceEntry[] = [];
      for (let i = 0; i < count; i += 1) {
        entries.push(decodeVialTapDance(await this.exchange(encodeVialGetTapDance(i))));
      }
      return entries;
    });
  }

  setTapDance(index: number, entry: VialTapDanceEntry): Promise<VialTapDanceEntry> {
    return this.serialized(async () => {
      await this.exchange(encodeVialSetTapDance(index, entry));
      return decodeVialTapDance(await this.exchange(encodeVialGetTapDance(index)));
    });
  }

  readCombos(count: number): Promise<VialComboEntry[]> {
    return this.serialized(async () => {
      const entries: VialComboEntry[] = [];
      for (let i = 0; i < count; i += 1) {
        entries.push(decodeVialCombo(await this.exchange(encodeVialGetCombo(i))));
      }
      return entries;
    });
  }

  setCombo(index: number, entry: VialComboEntry): Promise<VialComboEntry> {
    return this.serialized(async () => {
      await this.exchange(encodeVialSetCombo(index, entry));
      return decodeVialCombo(await this.exchange(encodeVialGetCombo(index)));
    });
  }

  readKeyOverrides(count: number): Promise<VialKeyOverrideEntry[]> {
    return this.serialized(async () => {
      const entries: VialKeyOverrideEntry[] = [];
      for (let i = 0; i < count; i += 1) {
        entries.push(decodeVialKeyOverride(await this.exchange(encodeVialGetKeyOverride(i))));
      }
      return entries;
    });
  }

  setKeyOverride(index: number, entry: VialKeyOverrideEntry): Promise<VialKeyOverrideEntry> {
    return this.serialized(async () => {
      await this.exchange(encodeVialSetKeyOverride(index, entry));
      return decodeVialKeyOverride(await this.exchange(encodeVialGetKeyOverride(index)));
    });
  }

  readAltRepeatKeys(count: number): Promise<VialAltRepeatKeyEntry[]> {
    return this.serialized(async () => {
      const entries: VialAltRepeatKeyEntry[] = [];
      for (let i = 0; i < count; i += 1) {
        entries.push(decodeVialAltRepeatKey(await this.exchange(encodeVialGetAltRepeatKey(i))));
      }
      return entries;
    });
  }

  setAltRepeatKey(index: number, entry: VialAltRepeatKeyEntry): Promise<VialAltRepeatKeyEntry> {
    return this.serialized(async () => {
      await this.exchange(encodeVialSetAltRepeatKey(index, entry));
      return decodeVialAltRepeatKey(await this.exchange(encodeVialGetAltRepeatKey(index)));
    });
  }
}
