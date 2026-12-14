/**
 * Rongyuan RY5088 (VID 0x3151 and rebrands) WebHID / Bridge keyboard driver.
 *
 * Ported for interoperability from compatible open-source protocol specs:
 * - dot-agi/ry5088-flasher (MIT License, Copyright (c) 2026 Pratyush Shukla)
 * - Lightning-13/monsgeek-rgb (MIT License)
 * - OpenRGB RoyuanKeyboardController (SPDX-License-Identifier: GPL-2.0-or-later)
 * - PashOK7/HallJoy (AGPL-3.0) & @openmouse/keyboard-protocol (AGPL-3.0-or-later)
 *
 * Status: experimental - untested on hardware.
 */

import type { KeyboardWorkspace } from "./keyboard-workspace.ts";
import type { KeyboardIdentityView } from "./types.ts";
import {
  RONGYUAN_CONFIG_USAGE,
  RONGYUAN_CONFIG_USAGE_PAGE,
  RONGYUAN_FEATURE_REPORT_ID,
  isRongyuanCandidatePid,
  lookupRongyuanDeviceById,
  lookupRongyuanPid,
  type RongyuanDeviceRecord,
  type RongyuanPidEntry,
} from "./rongyuan-devices.ts";
import {
  RONGYUAN_KEYMAP_PAGE_COUNT,
  RONGYUAN_KEYMAP_SLOT_COUNT,
  RONGYUAN_MACRO_READ_PAGES,
  RONGYUAN_MAG_READ_PAGES,
  RONGYUAN_MAG_SLOT_COUNT,
  RONGYUAN_MAG_SUBOP,
  RONGYUAN_MAG_WRITE_PAGES,
  RONGYUAN_PROFILE_COUNT,
  RONGYUAN_USERPIC_LED_SLOTS,
  RONGYUAN_USERPIC_READ_PAGES,
  buildFactoryReset,
  buildGetDebounce,
  buildGetFeatureList,
  buildGetInfo,
  buildGetKbOption,
  buildGetKeyMagMode,
  buildGetLedOnOff,
  buildGetLedParams,
  buildGetPollingRate,
  buildGetProfile,
  buildGetRevision,
  buildGetSleepTime,
  buildKeymapReadPage,
  buildKeymapWriteChunks,
  buildMacroReadPage,
  buildMacroWriteChunks,
  buildMagneticReadPage,
  buildMagneticWritePageU16,
  buildMagneticWriteSlotU16,
  buildMagneticWriteSlotU8,
  buildQueryBusy,
  buildSetCustomPictureMode,
  buildSetDebounce,
  buildSetDirectColor,
  buildSetKbOption,
  buildSetKeyMagMode,
  buildSetLedOnOff,
  buildSetLedParams,
  buildSetPollingRate,
  buildSetProfile,
  buildSetSleepTime,
  buildUserPicReadPage,
  buildUserPicWriteChunks,
  decodeBusyReady,
  decodeDebounce,
  decodeFeatureList,
  decodeGetInfo,
  decodeKbOption,
  decodeKeyMagMode,
  decodeKeymapReadPage,
  decodeLedOnOff,
  decodeLedParams,
  decodeMacroEvents,
  decodeMagneticReadPageU16,
  decodeMagneticReadPageU8,
  decodePollingRate,
  decodeProfile,
  decodeRevision,
  decodeSleepTime,
  decodeUserPicReadPage,
  encodeMacroEvents,
  type RongyuanDeviceInfo,
  type RongyuanKbOptions,
  type RongyuanKeymapEntry,
  type RongyuanLedParams,
  type RongyuanLedPowerState,
  type RongyuanLightingZone,
  type RongyuanMacroEvent,
  type RongyuanMagSubop,
  type RongyuanRgbColor,
  type RongyuanSleepTimers,
} from "./rongyuan-protocol.ts";

export const RONGYUAN_DRIVER_STATUS = "experimental - untested on hardware" as const;

export interface RongyuanMagnetismState {
  readonly globalMode: number | null;
  readonly pressTravel: readonly number[] | null;
  readonly liftTravel: readonly number[] | null;
  readonly rtPress: readonly number[] | null;
  readonly rtLift: readonly number[] | null;
  readonly keyModes: readonly number[] | null;
}

export interface RongyuanWorkspace {
  readonly experimentalStatus: typeof RONGYUAN_DRIVER_STATUS;
  readonly info: RongyuanDeviceInfo;
  readonly catalogRecord: RongyuanDeviceRecord | null;
  readonly pidEntry: RongyuanPidEntry | null;
  readonly revision: string | null;
  readonly featureList: readonly [number, number, number, number] | null;
  readonly activeProfile: number;
  readonly profileCount: number;
  readonly pollingRateHz: number | null;
  readonly pollingCode: number | null;
  readonly debounceMs: number | null;
  readonly kbOptions: RongyuanKbOptions | null;
  readonly sleepTimers: RongyuanSleepTimers | null;
  readonly ledPower: RongyuanLedPowerState | null;
  readonly mainLighting: RongyuanLedParams | null;
  readonly sideLighting: RongyuanLedParams | null;
  readonly userPicLayer: number;
  readonly userPic: readonly RongyuanRgbColor[] | null;
  readonly keymapOsLayer: number;
  readonly keymap: readonly RongyuanKeymapEntry[] | null;
  readonly macroSlot: number;
  readonly macroEvents: readonly RongyuanMacroEvent[] | null;
  readonly magnetism: RongyuanMagnetismState;
}

export type RongyuanCommand =
  | { readonly kind: "refresh" }
  | { readonly kind: "rongyuanProfile"; readonly profile: number }
  | { readonly kind: "rongyuanPolling"; readonly hz: number }
  | { readonly kind: "rongyuanDebounce"; readonly ms: number }
  | { readonly kind: "rongyuanKbOptions"; readonly options: RongyuanKbOptions }
  | { readonly kind: "rongyuanSleep"; readonly timers: RongyuanSleepTimers }
  | { readonly kind: "rongyuanLedPower"; readonly power: RongyuanLedPowerState }
  | { readonly kind: "rongyuanLighting"; readonly zone: RongyuanLightingZone; readonly params: RongyuanLedParams }
  | { readonly kind: "rongyuanDirectColor"; readonly r: number; readonly g: number; readonly b: number }
  | { readonly kind: "rongyuanUserPicRead"; readonly layer?: number }
  | { readonly kind: "rongyuanUserPicWrite"; readonly leds: readonly RongyuanRgbColor[]; readonly layer?: number }
  | { readonly kind: "rongyuanKeymapRead"; readonly osLayer?: number }
  | { readonly kind: "rongyuanKeymapWrite"; readonly entries: readonly RongyuanKeymapEntry[]; readonly osLayer?: number }
  | { readonly kind: "rongyuanMacroRead"; readonly slot: number }
  | { readonly kind: "rongyuanMacroWrite"; readonly slot: number; readonly events: readonly RongyuanMacroEvent[]; readonly legacyOpcode?: boolean }
  | { readonly kind: "rongyuanMagRead" }
  | { readonly kind: "rongyuanMagSlotWrite"; readonly subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>; readonly slot: number; readonly value: number }
  | { readonly kind: "rongyuanMagColumnWrite"; readonly subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>; readonly values: readonly number[] }
  | { readonly kind: "rongyuanMagKeyModeSlot"; readonly slot: number; readonly mode: number }
  | { readonly kind: "rongyuanMagGlobalMode"; readonly mode: number }
  | { readonly kind: "rongyuanFactoryReset" };

export interface RongyuanSender {
  readonly device: HIDDevice;
  open(): Promise<void>;
  close(): Promise<void>;
  readIdentityInfo(): Promise<{
    info: RongyuanDeviceInfo;
    catalogRecord: RongyuanDeviceRecord | null;
    pidEntry: RongyuanPidEntry | null;
  }>;
  readWorkspace(options?: { userPicLayer?: number; keymapOsLayer?: number; macroSlot?: number; includeHeavy?: boolean }): Promise<RongyuanWorkspace>;
  setProfile(profile: number): Promise<number>;
  setPollingRate(hz: number): Promise<{ code: number; hz: number | null }>;
  setDebounce(ms: number): Promise<number>;
  setKbOptions(options: RongyuanKbOptions): Promise<RongyuanKbOptions>;
  setSleepTimers(timers: RongyuanSleepTimers): Promise<RongyuanSleepTimers>;
  setLedPower(power: RongyuanLedPowerState): Promise<RongyuanLedPowerState>;
  setLedParams(zone: RongyuanLightingZone, params: RongyuanLedParams): Promise<RongyuanLedParams>;
  setDirectColor(r: number, g: number, b: number): Promise<void>;
  readUserPic(layer: number): Promise<RongyuanRgbColor[]>;
  writeUserPic(leds: readonly RongyuanRgbColor[], layer: number): Promise<RongyuanRgbColor[]>;
  readKeymap(profile: number, osLayer: number): Promise<RongyuanKeymapEntry[]>;
  writeKeymap(profile: number, entries: readonly RongyuanKeymapEntry[], osLayer: number): Promise<RongyuanKeymapEntry[]>;
  readMacro(slot: number): Promise<RongyuanMacroEvent[]>;
  writeMacro(slot: number, events: readonly RongyuanMacroEvent[], legacyOpcode?: boolean): Promise<RongyuanMacroEvent[]>;
  readMagnetism(): Promise<RongyuanMagnetismState>;
  writeMagnetismSlot(subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>, slot: number, value: number): Promise<number[]>;
  writeMagnetismColumn(subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>, values: readonly number[]): Promise<number[]>;
  writeKeyModeSlot(slot: number, mode: number): Promise<number[]>;
  setGlobalMagMode(mode: number): Promise<number>;
  factoryReset(): Promise<void>;
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function hasConfigCollection(collections: readonly HIDCollectionInfo[]): boolean {
  return collections.some(
    (collection) =>
      (collection.usagePage === RONGYUAN_CONFIG_USAGE_PAGE && collection.usage === RONGYUAN_CONFIG_USAGE)
      || hasConfigCollection(collection.children),
  );
}

/**
 * Low-level WebHID / Bridge transport for Rongyuan RY5088 keyboards.
 * Every HID Feature report transfer is serialized on a promise queue.
 */
export class RongyuanKeyboardHidClient implements RongyuanSender {
  readonly device: HIDDevice;
  private queue: Promise<void> = Promise.resolve();
  private cachedInfo: RongyuanDeviceInfo | null = null;

  constructor(device: HIDDevice) {
    this.device = device;
  }

  static isSupported(device: HIDDevice): boolean {
    return isRongyuanCandidatePid(device.vendorId, device.productId)
      && hasConfigCollection(device.collections);
  }

  private serialized<T>(operation: () => Promise<T>): Promise<T> {
    const next = this.queue.then(operation);
    this.queue = next.then(
      () => undefined,
      () => undefined,
    );
    return next;
  }

  async open(): Promise<void> {
    if (!RongyuanKeyboardHidClient.isSupported(this.device)) {
      throw new Error("Not a supported Rongyuan RY5088 configuration interface.");
    }
    if (!this.device.opened) {
      await this.device.open();
    }
  }

  async close(): Promise<void> {
    if (this.device.opened) {
      await this.device.close();
    }
  }

  private async transfer(frame: Uint8Array): Promise<Uint8Array> {
    await this.open();
    await this.device.sendFeatureReport(RONGYUAN_FEATURE_REPORT_ID, frame as BufferSource);
    const view = await this.device.receiveFeatureReport(RONGYUAN_FEATURE_REPORT_ID);
    return new Uint8Array(view.buffer, view.byteOffset, view.byteLength).slice();
  }

  private async sendOnly(frame: Uint8Array): Promise<void> {
    await this.open();
    await this.device.sendFeatureReport(RONGYUAN_FEATURE_REPORT_ID, frame as BufferSource);
  }

  private async waitUntilReady(maxAttempts = 12, intervalMs = 15): Promise<void> {
    for (let attempt = 0; attempt < maxAttempts; attempt += 1) {
      const reply = await this.transfer(buildQueryBusy());
      if (decodeBusyReady(reply)) return;
      if (attempt + 1 < maxAttempts) await delay(intervalMs);
    }
    throw new Error("Rongyuan keyboard stayed busy during USERPIC transfer.");
  }

  private async readIdentityInternal(): Promise<{
    info: RongyuanDeviceInfo;
    catalogRecord: RongyuanDeviceRecord | null;
    pidEntry: RongyuanPidEntry | null;
  }> {
    const info = decodeGetInfo(await this.transfer(buildGetInfo()));
    this.cachedInfo = info;
    return {
      info,
      catalogRecord: lookupRongyuanDeviceById(info.devId),
      pidEntry: lookupRongyuanPid(this.device.vendorId, this.device.productId),
    };
  }

  readIdentityInfo() {
    return this.serialized(() => this.readIdentityInternal());
  }

  private async readU16MagColumn(
    subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>,
  ): Promise<number[]> {
    const values: number[] = [];
    for (let page = 0; page < RONGYUAN_MAG_READ_PAGES; page += 1) {
      values.push(...decodeMagneticReadPageU16(await this.transfer(buildMagneticReadPage(subop, page))));
    }
    return values.slice(0, RONGYUAN_MAG_SLOT_COUNT);
  }

  private async readKeyModesInternal(): Promise<number[]> {
    const values: number[] = [];
    for (let page = 0; page < 2; page += 1) {
      values.push(...decodeMagneticReadPageU8(await this.transfer(buildMagneticReadPage(RONGYUAN_MAG_SUBOP.keyMode, page))));
    }
    return values.slice(0, RONGYUAN_MAG_SLOT_COUNT);
  }

  private async readMagnetismInternal(): Promise<RongyuanMagnetismState> {
    const globalMode = await this.transfer(buildGetKeyMagMode())
      .then(decodeKeyMagMode)
      .catch(() => null);
    const pressTravel = await this.readU16MagColumn(RONGYUAN_MAG_SUBOP.pressTravel).catch(() => null);
    const liftTravel = await this.readU16MagColumn(RONGYUAN_MAG_SUBOP.liftTravel).catch(() => null);
    const rtPress = await this.readU16MagColumn(RONGYUAN_MAG_SUBOP.rtPress).catch(() => null);
    const rtLift = await this.readU16MagColumn(RONGYUAN_MAG_SUBOP.rtLift).catch(() => null);
    const keyModes = await this.readKeyModesInternal().catch(() => null);
    return { globalMode, pressTravel, liftTravel, rtPress, rtLift, keyModes };
  }

  readWorkspace(options?: {
    userPicLayer?: number;
    keymapOsLayer?: number;
    macroSlot?: number;
    includeHeavy?: boolean;
  }): Promise<RongyuanWorkspace> {
    return this.serialized(async () => {
      const { info, catalogRecord, pidEntry } = await this.readIdentityInternal();
      const rev = await this.transfer(buildGetRevision())
        .then((f) => {
          const r = decodeRevision(f);
          return `${r.major}.${String(r.minor).padStart(2, "0")}`;
        })
        .catch(() => null);
      const featureList = await this.transfer(buildGetFeatureList())
        .then(decodeFeatureList)
        .catch(() => null);
      const activeProfile = await this.transfer(buildGetProfile())
        .then(decodeProfile)
        .catch(() => 0);
      const polling = await this.transfer(buildGetPollingRate())
        .then(decodePollingRate)
        .catch(() => ({ code: null, hz: null }));
      const debounceMs = await this.transfer(buildGetDebounce())
        .then(decodeDebounce)
        .catch(() => null);
      const kbOptions = await this.transfer(buildGetKbOption())
        .then(decodeKbOption)
        .catch(() => null);
      const sleepTimers = await this.transfer(buildGetSleepTime())
        .then(decodeSleepTime)
        .catch(() => null);
      const ledPower = await this.transfer(buildGetLedOnOff())
        .then(decodeLedOnOff)
        .catch(() => null);
      const mainLighting = await this.transfer(buildGetLedParams("main"))
        .then((f) => decodeLedParams(f, "main"))
        .catch(() => null);
      const sideLighting = await this.transfer(buildGetLedParams("side"))
        .then((f) => decodeLedParams(f, "side"))
        .catch(() => null);

      const userPicLayer = options?.userPicLayer ?? 0;
      const keymapOsLayer = options?.keymapOsLayer ?? 0;
      const macroSlot = options?.macroSlot ?? 0;
      const includeHeavy = options?.includeHeavy ?? true;

      const userPic = includeHeavy
        ? await this.readUserPicInternal(userPicLayer).catch(() => null)
        : null;
      const keymap = includeHeavy
        ? await this.readKeymapInternal(activeProfile, keymapOsLayer).catch(() => null)
        : null;
      const macroEvents = includeHeavy
        ? await this.readMacroInternal(macroSlot).catch(() => null)
        : null;
      const magnetism = includeHeavy
        ? await this.readMagnetismInternal()
        : {
          globalMode: null,
          pressTravel: null,
          liftTravel: null,
          rtPress: null,
          rtLift: null,
          keyModes: null,
        };

      return {
        experimentalStatus: RONGYUAN_DRIVER_STATUS,
        info,
        catalogRecord,
        pidEntry,
        revision: rev,
        featureList,
        activeProfile,
        profileCount: RONGYUAN_PROFILE_COUNT,
        pollingRateHz: polling.hz,
        pollingCode: polling.code,
        debounceMs,
        kbOptions,
        sleepTimers,
        ledPower,
        mainLighting,
        sideLighting,
        userPicLayer,
        userPic,
        keymapOsLayer,
        keymap,
        macroSlot,
        macroEvents,
        magnetism,
      };
    });
  }

  setProfile(profile: number): Promise<number> {
    return this.serialized(async () => {
      await this.sendOnly(buildSetProfile(profile));
      const confirmed = decodeProfile(await this.transfer(buildGetProfile()));
      if (confirmed !== profile) {
        throw new Error(`Rongyuan keyboard did not confirm profile ${profile}.`);
      }
      return confirmed;
    });
  }

  setPollingRate(hz: number): Promise<{ code: number; hz: number | null }> {
    return this.serialized(async () => {
      await this.sendOnly(buildSetPollingRate(hz));
      const confirmed = decodePollingRate(await this.transfer(buildGetPollingRate()));
      if (confirmed.hz !== hz) {
        throw new Error(`Rongyuan keyboard did not confirm ${hz} Hz polling rate.`);
      }
      return confirmed;
    });
  }

  setDebounce(ms: number): Promise<number> {
    return this.serialized(async () => {
      await this.sendOnly(buildSetDebounce(ms));
      const confirmed = decodeDebounce(await this.transfer(buildGetDebounce()));
      if (confirmed !== ms) {
        throw new Error(`Rongyuan keyboard did not confirm ${ms} ms debounce.`);
      }
      return confirmed;
    });
  }

  setKbOptions(options: RongyuanKbOptions): Promise<RongyuanKbOptions> {
    return this.serialized(async () => {
      await this.sendOnly(buildSetKbOption(options));
      const confirmed = decodeKbOption(await this.transfer(buildGetKbOption()));
      if (confirmed.osMode !== options.osMode || confirmed.winLock !== options.winLock) {
        throw new Error("Rongyuan keyboard did not confirm keyboard options.");
      }
      return confirmed;
    });
  }

  setSleepTimers(timers: RongyuanSleepTimers): Promise<RongyuanSleepTimers> {
    return this.serialized(async () => {
      await this.sendOnly(buildSetSleepTime(timers));
      return decodeSleepTime(await this.transfer(buildGetSleepTime()));
    });
  }

  setLedPower(power: RongyuanLedPowerState): Promise<RongyuanLedPowerState> {
    return this.serialized(async () => {
      await this.sendOnly(buildSetLedOnOff(power));
      const confirmed = decodeLedOnOff(await this.transfer(buildGetLedOnOff()));
      if (confirmed.mainOn !== power.mainOn || confirmed.sideOn !== power.sideOn) {
        throw new Error("Rongyuan keyboard did not confirm LED power state.");
      }
      return confirmed;
    });
  }

  setLedParams(zone: RongyuanLightingZone, params: RongyuanLedParams): Promise<RongyuanLedParams> {
    return this.serialized(async () => {
      await this.sendOnly(buildSetLedParams(zone, params));
      const confirmed = decodeLedParams(await this.transfer(buildGetLedParams(zone)), zone);
      if (
        confirmed.mode !== params.mode
        || confirmed.brightness !== params.brightness
        || confirmed.speed !== params.speed
      ) {
        throw new Error(`Rongyuan keyboard did not confirm ${zone} lighting update.`);
      }
      return confirmed;
    });
  }

  setDirectColor(r: number, g: number, b: number): Promise<void> {
    return this.serialized(() => this.sendOnly(buildSetDirectColor(r, g, b)));
  }

  private async readUserPicInternal(layer: number): Promise<RongyuanRgbColor[]> {
    const leds: RongyuanRgbColor[] = [];
    for (let page = 0; page < RONGYUAN_USERPIC_READ_PAGES; page += 1) {
      leds.push(...decodeUserPicReadPage(await this.transfer(buildUserPicReadPage(page, layer))));
    }
    return leds.slice(0, RONGYUAN_USERPIC_LED_SLOTS);
  }

  readUserPic(layer = 0): Promise<RongyuanRgbColor[]> {
    return this.serialized(() => this.readUserPicInternal(layer));
  }

  writeUserPic(leds: readonly RongyuanRgbColor[], layer = 0): Promise<RongyuanRgbColor[]> {
    return this.serialized(async () => {
      await this.sendOnly(buildSetCustomPictureMode());
      const chunks = buildUserPicWriteChunks(leds, layer);
      for (const chunk of chunks) {
        await this.waitUntilReady();
        await this.sendOnly(chunk);
      }
      return leds.slice(0, RONGYUAN_USERPIC_LED_SLOTS);
    });
  }

  private async readKeymapInternal(profile: number, osLayer: number): Promise<RongyuanKeymapEntry[]> {
    const entries: RongyuanKeymapEntry[] = [];
    for (let page = 0; page < RONGYUAN_KEYMAP_PAGE_COUNT; page += 1) {
      entries.push(...decodeKeymapReadPage(await this.transfer(buildKeymapReadPage(profile, page, osLayer))));
    }
    return entries.slice(0, RONGYUAN_KEYMAP_SLOT_COUNT);
  }

  readKeymap(profile: number, osLayer = 0): Promise<RongyuanKeymapEntry[]> {
    return this.serialized(() => this.readKeymapInternal(profile, osLayer));
  }

  writeKeymap(
    profile: number,
    entries: readonly RongyuanKeymapEntry[],
    osLayer = 0,
  ): Promise<RongyuanKeymapEntry[]> {
    return this.serialized(async () => {
      const frames = buildKeymapWriteChunks(profile, entries, osLayer);
      for (const frame of frames) {
        await this.sendOnly(frame);
      }
      return this.readKeymapInternal(profile, osLayer);
    });
  }

  private async readMacroInternal(slot: number): Promise<RongyuanMacroEvent[]> {
    const buffer = new Uint8Array(RONGYUAN_MACRO_READ_PAGES * 64);
    for (let page = 0; page < RONGYUAN_MACRO_READ_PAGES; page += 1) {
      const reply = await this.transfer(buildMacroReadPage(slot, page));
      buffer.set(reply.subarray(0, 64), page * 64);
    }
    return decodeMacroEvents(buffer);
  }

  readMacro(slot: number): Promise<RongyuanMacroEvent[]> {
    return this.serialized(() => this.readMacroInternal(slot));
  }

  writeMacro(
    slot: number,
    events: readonly RongyuanMacroEvent[],
    legacyOpcode = false,
  ): Promise<RongyuanMacroEvent[]> {
    return this.serialized(async () => {
      const buffer = encodeMacroEvents(events);
      const chunks = buildMacroWriteChunks(slot, buffer, legacyOpcode ? 0x16 : 0x0b);
      for (const chunk of chunks) {
        await this.sendOnly(chunk);
      }
      return events.slice();
    });
  }

  readMagnetism(): Promise<RongyuanMagnetismState> {
    return this.serialized(() => this.readMagnetismInternal());
  }

  writeMagnetismSlot(
    subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>,
    slot: number,
    value: number,
  ): Promise<number[]> {
    return this.serialized(async () => {
      await this.sendOnly(buildMagneticWriteSlotU16(subop, slot, value, true));
      const confirmed = await this.readU16MagColumn(subop);
      if (confirmed[slot] !== value) {
        throw new Error(`Rongyuan keyboard did not confirm magnetism slot ${slot}.`);
      }
      return confirmed;
    });
  }

  writeMagnetismColumn(
    subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>,
    values: readonly number[],
  ): Promise<number[]> {
    return this.serialized(async () => {
      for (let page = 0; page < RONGYUAN_MAG_WRITE_PAGES; page += 1) {
        const frame = buildMagneticWritePageU16(
          subop,
          page,
          values,
          page === RONGYUAN_MAG_WRITE_PAGES - 1,
        );
        await this.sendOnly(frame);
      }
      const confirmed = await this.readU16MagColumn(subop);
      if (confirmed.some((v, idx) => v !== values[idx])) {
        throw new Error("Rongyuan keyboard did not confirm bulk magnetism update.");
      }
      return confirmed;
    });
  }

  writeKeyModeSlot(slot: number, mode: number): Promise<number[]> {
    return this.serialized(async () => {
      await this.sendOnly(buildMagneticWriteSlotU8(slot, mode, true));
      const confirmed = await this.readKeyModesInternal();
      if (confirmed[slot] !== mode) {
        throw new Error(`Rongyuan keyboard did not confirm key mode on slot ${slot}.`);
      }
      return confirmed;
    });
  }

  setGlobalMagMode(mode: number): Promise<number> {
    return this.serialized(async () => {
      await this.sendOnly(buildSetKeyMagMode(mode));
      const confirmed = decodeKeyMagMode(await this.transfer(buildGetKeyMagMode()));
      if (confirmed !== mode) {
        throw new Error("Rongyuan keyboard did not confirm global magnetism mode.");
      }
      return confirmed;
    });
  }

  factoryReset(): Promise<void> {
    return this.serialized(() => this.sendOnly(buildFactoryReset()));
  }

  get lastInfo(): RongyuanDeviceInfo | null {
    return this.cachedInfo;
  }
}

/**
 * Panel-side KeyboardClient adapter for the Rongyuan RY5088 chip family.
 *
 * Status: experimental - untested on hardware.
 */
export class RongyuanKeyboardClient {
  readonly family = "rongyuan" as const;
  readonly experimental = true;
  readonly experimentalStatus = RONGYUAN_DRIVER_STATUS;
  readonly device: HIDDevice;
  faulted = false;

  private readonly client: RongyuanSender;
  private resolvedBrand: string;
  private resolvedName: string;
  private current: RongyuanWorkspace | null = null;
  private pendingRecovery: (Partial<KeyboardWorkspace> & { rongyuan?: RongyuanWorkspace | null }) | null = null;

  constructor(device: HIDDevice, sender: RongyuanSender = new RongyuanKeyboardHidClient(device)) {
    this.device = device;
    this.client = sender;
    const pidHint = lookupRongyuanPid(device.vendorId, device.productId);
    this.resolvedBrand = pidHint?.brandHint ?? "Rongyuan";
    this.resolvedName = device.productName || pidHint?.modelHint || "Rongyuan RY5088 Keyboard";
  }

  static isSupported(device: HIDDevice): boolean {
    return RongyuanKeyboardHidClient.isSupported(device);
  }

  get brand(): string {
    return this.resolvedBrand;
  }

  get name(): string {
    return this.resolvedName;
  }

  recoveredWorkspace(): (Partial<KeyboardWorkspace> & { rongyuan?: RongyuanWorkspace | null }) | null {
    const recovered = this.pendingRecovery;
    this.pendingRecovery = null;
    return recovered;
  }

  open(): Promise<void> {
    return this.client.open();
  }

  close(): Promise<void> {
    return this.client.close();
  }

  async readIdentity(): Promise<KeyboardIdentityView> {
    const { info, catalogRecord, pidEntry } = await this.guard(() => this.client.readIdentityInfo());
    if (catalogRecord) {
      this.resolvedBrand = catalogRecord.brand;
      this.resolvedName = catalogRecord.displayName;
    } else if (pidEntry) {
      this.resolvedBrand = pidEntry.brandHint;
      this.resolvedName = this.device.productName || pidEntry.modelHint;
    }
    return {
      brand: this.resolvedBrand,
      name: this.resolvedName,
      boardId: info.devId,
      capabilities: null,
      firmwareVersion: info.versionString,
      appVersion: null,
      pcbVersion: catalogRecord?.internalName ?? null,
      serial: null,
    };
  }

  async command(
    command: RongyuanCommand,
  ): Promise<Partial<KeyboardWorkspace> & { rongyuan?: RongyuanWorkspace | null }> {
    return this.guard(async () => {
      switch (command.kind) {
        case "refresh": {
          const workspace = await this.client.readWorkspace({
            userPicLayer: this.current?.userPicLayer ?? 0,
            keymapOsLayer: this.current?.keymapOsLayer ?? 0,
            macroSlot: this.current?.macroSlot ?? 0,
          });
          return { rongyuan: workspace };
        }
        case "rongyuanProfile": {
          await this.client.setProfile(command.profile);
          this.pendingRecovery = { rongyuan: undefined };
          const workspace = await this.client.readWorkspace({
            userPicLayer: this.current?.userPicLayer ?? 0,
            keymapOsLayer: this.current?.keymapOsLayer ?? 0,
            macroSlot: this.current?.macroSlot ?? 0,
          });
          this.pendingRecovery = null;
          return { rongyuan: workspace };
        }
        case "rongyuanPolling": {
          const confirmed = await this.client.setPollingRate(command.hz);
          return {
            rongyuan: this.patch({
              pollingRateHz: confirmed.hz,
              pollingCode: confirmed.code,
            }),
          };
        }
        case "rongyuanDebounce": {
          const debounceMs = await this.client.setDebounce(command.ms);
          return { rongyuan: this.patch({ debounceMs }) };
        }
        case "rongyuanKbOptions": {
          const kbOptions = await this.client.setKbOptions(command.options);
          return { rongyuan: this.patch({ kbOptions }) };
        }
        case "rongyuanSleep": {
          const sleepTimers = await this.client.setSleepTimers(command.timers);
          return { rongyuan: this.patch({ sleepTimers }) };
        }
        case "rongyuanLedPower": {
          const ledPower = await this.client.setLedPower(command.power);
          return { rongyuan: this.patch({ ledPower }) };
        }
        case "rongyuanLighting": {
          const confirmed = await this.client.setLedParams(command.zone, command.params);
          return {
            rongyuan: this.patch(
              command.zone === "main" ? { mainLighting: confirmed } : { sideLighting: confirmed },
            ),
          };
        }
        case "rongyuanDirectColor": {
          await this.client.setDirectColor(command.r, command.g, command.b);
          return this.current ? { rongyuan: this.current } : {};
        }
        case "rongyuanUserPicRead": {
          const layer = command.layer ?? this.current?.userPicLayer ?? 0;
          const userPic = await this.client.readUserPic(layer);
          return { rongyuan: this.patch({ userPicLayer: layer, userPic }) };
        }
        case "rongyuanUserPicWrite": {
          const layer = command.layer ?? this.current?.userPicLayer ?? 0;
          const userPic = await this.client.writeUserPic(command.leds, layer);
          const prev = this.requireCurrent();
          const mainLighting: RongyuanLedParams | null = prev.mainLighting
            ? { ...prev.mainLighting, mode: 0x0d }
            : null;
          return { rongyuan: this.patch({ userPicLayer: layer, userPic, mainLighting }) };
        }
        case "rongyuanKeymapRead": {
          const prev = this.requireCurrent();
          const osLayer = command.osLayer ?? prev.keymapOsLayer;
          const keymap = await this.client.readKeymap(prev.activeProfile, osLayer);
          return { rongyuan: this.patch({ keymapOsLayer: osLayer, keymap }) };
        }
        case "rongyuanKeymapWrite": {
          const prev = this.requireCurrent();
          const osLayer = command.osLayer ?? prev.keymapOsLayer;
          const keymap = await this.client.writeKeymap(prev.activeProfile, command.entries, osLayer);
          return { rongyuan: this.patch({ keymapOsLayer: osLayer, keymap }) };
        }
        case "rongyuanMacroRead": {
          const macroEvents = await this.client.readMacro(command.slot);
          return { rongyuan: this.patch({ macroSlot: command.slot, macroEvents }) };
        }
        case "rongyuanMacroWrite": {
          const macroEvents = await this.client.writeMacro(
            command.slot,
            command.events,
            command.legacyOpcode ?? false,
          );
          return { rongyuan: this.patch({ macroSlot: command.slot, macroEvents }) };
        }
        case "rongyuanMagRead": {
          const magnetism = await this.client.readMagnetism();
          return { rongyuan: this.patch({ magnetism }) };
        }
        case "rongyuanMagSlotWrite": {
          const updated = await this.client.writeMagnetismSlot(command.subop, command.slot, command.value);
          return { rongyuan: this.patchMagnetism(command.subop, updated) };
        }
        case "rongyuanMagColumnWrite": {
          const updated = await this.client.writeMagnetismColumn(command.subop, command.values);
          return { rongyuan: this.patchMagnetism(command.subop, updated) };
        }
        case "rongyuanMagKeyModeSlot": {
          const keyModes = await this.client.writeKeyModeSlot(command.slot, command.mode);
          const prev = this.requireCurrent();
          return {
            rongyuan: this.patch({ magnetism: { ...prev.magnetism, keyModes } }),
          };
        }
        case "rongyuanMagGlobalMode": {
          const globalMode = await this.client.setGlobalMagMode(command.mode);
          const prev = this.requireCurrent();
          return {
            rongyuan: this.patch({ magnetism: { ...prev.magnetism, globalMode } }),
          };
        }
        case "rongyuanFactoryReset": {
          await this.client.factoryReset();
          const workspace = await this.client.readWorkspace({
            userPicLayer: 0,
            keymapOsLayer: 0,
            macroSlot: 0,
          });
          return { rongyuan: workspace };
        }
        default:
          throw new Error("Unsupported command for Rongyuan RY5088 keyboard.");
      }
    });
  }

  private requireCurrent(): RongyuanWorkspace {
    if (!this.current) {
      throw new Error("Read the Rongyuan keyboard before changing settings.");
    }
    return this.current;
  }

  private patch(update: Partial<RongyuanWorkspace>): RongyuanWorkspace {
    const prev = this.requireCurrent();
    const next: RongyuanWorkspace = { ...prev, ...update };
    this.current = next;
    return next;
  }

  private patchMagnetism(
    subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>,
    values: readonly number[],
  ): RongyuanWorkspace {
    const prev = this.requireCurrent();
    const m = prev.magnetism;
    const nextMag: RongyuanMagnetismState = {
      ...m,
      ...(subop === RONGYUAN_MAG_SUBOP.pressTravel ? { pressTravel: values } : {}),
      ...(subop === RONGYUAN_MAG_SUBOP.liftTravel ? { liftTravel: values } : {}),
      ...(subop === RONGYUAN_MAG_SUBOP.rtPress ? { rtPress: values } : {}),
      ...(subop === RONGYUAN_MAG_SUBOP.rtLift ? { rtLift: values } : {}),
    };
    return this.patch({ magnetism: nextMag });
  }

  private async guard<T>(run: () => Promise<T>): Promise<T> {
    try {
      const result = await run();
      if (result && typeof result === "object" && "rongyuan" in result && result.rongyuan) {
        this.current = result.rongyuan as RongyuanWorkspace;
      }
      return result;
    } catch (error) {
      if (!(error instanceof RangeError)) {
        this.faulted = true;
      }
      throw error;
    }
  }
}
