import {
  ATK_ADVANCED_SLOTS,
  ATK_CONFIG_USAGE,
  ATK_CONFIG_USAGE_PAGE,
  ATK_LIGHT_ZONE,
  ATK_REPORT_RATES,
  ATK_SLEEP_NEVER,
  ATK_VENDOR_ID,
  atkIsFirmwareV2,
  atkKeyboardProduct,
  type AtkKeyboardProduct,
  type AtkLightZone,
  type AtkRgb,
} from "@openmouse/keyboard-protocol/atk";
import type { KeyboardStatus } from "@openmouse/keyboard-protocol/drivers";
import type { AtkKeyboardHidClient, AtkKeyboardState } from "@openmouse/keyboard-protocol/drivers/atk/hid";
import { describeViaKeycode } from "@openmouse/keyboard-protocol/via";
import type {
  AtkKeyTravelEntry,
  AtkKeyboardCapabilities,
  AtkKeyboardCommand,
  AtkKeyboardWorkspace,
} from "./atk-keyboard-workspace.ts";
import type { KeyboardClient } from "./keyboard-client.ts";
import type { KeyboardCommand, KeyboardWorkspace } from "./keyboard-workspace.ts";
import type { KeyboardIdentityView, KeyboardPollingView } from "./types.ts";

export const ATK_DEFAULT_TRAVEL_BOUNDS = {
  travelMin: 0.1,
  travelMax: 4.0,
  travelStep: 0.05,
  rtMin: 0.05,
  rtMax: 2.0,
  rtStep: 0.05,
} as const;

export const ATK_MAX_DEAD_ZONE_MM = 2.0;

const SUPPORTED_POLLING_RATES = ATK_REPORT_RATES.map(([hz]) => hz).sort((a, b) => a - b);
const ALL_ZONES: readonly AtkLightZone[] = [
  ATK_LIGHT_ZONE.logo,
  ATK_LIGHT_ZONE.side,
  ATK_LIGHT_ZONE.front,
  ATK_LIGHT_ZONE.button,
];

function hasConfigCollection(collections: readonly HIDCollectionInfo[]): boolean {
  return collections.some(
    (collection) =>
      (collection.usagePage === ATK_CONFIG_USAGE_PAGE && collection.usage === ATK_CONFIG_USAGE)
      || hasConfigCollection(collection.children),
  );
}

export function atkKeyId(row: number, col: number): string {
  return `${row}:${col}`;
}

export function atkKeyIndex(row: number, col: number, cols: number): number {
  return row * cols + col;
}

/** Decode a 16-bit QMK/VIA keycode from ATK's keymap buffer. */
export function atkKeycodeLegend(code: number | undefined): { label: string; title: string } {
  if (code === undefined || code === 0) return { label: "—", title: "Unassigned" };
  return describeViaKeycode(code, 12);
}

/** Derive feature and transport capabilities from the catalog entry and board state. */
export function atkCapabilities(
  product: AtkKeyboardProduct,
  state: AtkKeyboardState,
  firmwareVersion: string | null,
): AtkKeyboardCapabilities {
  const hasMatrix = product.rows !== null && product.cols !== null && product.rows > 0 && product.cols > 0;
  const parsedFirmware = firmwareVersion !== null ? Number(firmwareVersion) : Number.NaN;
  const firmware = Number.isFinite(parsedFirmware) ? { text: firmwareVersion!, value: parsedFirmware } : null;
  return {
    isMagneticHe: true,
    hasMatrix,
    rows: product.rows,
    cols: product.cols,
    hasTravelLimits: state.travelLimits !== null && state.travelLimits.travelMax > 0,
    isWireless: /2\.4G/i.test(product.name),
    isFirmwareV2: atkIsFirmwareV2(firmware),
    supportsKeymapRead: hasMatrix,
    supportsPerKeyLighting: hasMatrix,
    supportsPerKeyTravel: true,
    supportsAdvancedKeys: true,
    supportsZoneLighting: true,
    supportsKeymapWrite: false,
    supportsLayers: false,
    supportsMacros: false,
    supportsBatteryHid: false,
  };
}

function isAtkCommand(command: KeyboardCommand): command is AtkKeyboardCommand {
  return command.kind.startsWith("atk");
}

function assertByte(value: number, label: string): void {
  if (!Number.isInteger(value) || value < 0 || value > 255) {
    throw new RangeError(`${label} must be a whole number from 0 to 255.`);
  }
}

function assertRgb(color: AtkRgb): void {
  assertByte(color[0], "Red");
  assertByte(color[1], "Green");
  assertByte(color[2], "Blue");
}

function assertAdvancedSlot(index: number): void {
  if (!Number.isInteger(index) || index < 0 || index >= ATK_ADVANCED_SLOTS) {
    throw new RangeError(`Advanced slot must be between 0 and ${ATK_ADVANCED_SLOTS - 1}.`);
  }
}

function assertZone(zone: number): asserts zone is AtkLightZone {
  if (!ALL_ZONES.includes(zone as AtkLightZone)) {
    throw new RangeError("Unknown ATK lighting zone.");
  }
}

function assertMmInRange(value: number, min: number, max: number, label: string): void {
  if (!Number.isFinite(value) || value < min - 1e-6 || value > max + 1e-6) {
    throw new RangeError(`${label} must be between ${min} and ${max} mm.`);
  }
}

function fallbackAtkState(productId: number): AtkKeyboardState {
  return {
    productId,
    protocolVersion: null,
    travelLimits: null,
    deadZone: null,
    feature: null,
    gameMode: null,
    aiMatch: null,
    bottomOptimize: null,
    reportRate: null,
    sleepSeconds: null,
    light: null,
  };
}

/**
 * Panel-side wrapper over `@openmouse/keyboard-protocol/drivers/atk/hid`
 * for ATK, EDGE, RS, Velota, and MADLIONS keyboards (`0x373B`).
 */
export class AtkKeyboardClient implements KeyboardClient {
  readonly family = "atk" as const;
  readonly brand = "ATK";
  readonly device: HIDDevice;
  private readonly product: AtkKeyboardProduct | undefined;
  private loaded: Promise<AtkKeyboardHidClient> | null = null;
  private lastStatus: KeyboardStatus | null = null;
  private current: AtkKeyboardWorkspace | null = null;
  private recovered: Partial<KeyboardWorkspace> | null = null;

  constructor(device: HIDDevice) {
    this.device = device;
    this.product = atkKeyboardProduct(device.productId);
  }

  static isSupported(device: HIDDevice): boolean {
    return (
      device.vendorId === ATK_VENDOR_ID
      && atkKeyboardProduct(device.productId) !== undefined
      && hasConfigCollection(device.collections)
    );
  }

  get name(): string {
    return this.product?.name ?? (this.device.productName || "ATK keyboard");
  }

  private driver(): Promise<AtkKeyboardHidClient> {
    this.loaded ??= import("@openmouse/keyboard-protocol/drivers/atk/hid")
      .then(({ AtkKeyboardHidClient }) => new AtkKeyboardHidClient(this.device));
    return this.loaded;
  }

  async open(): Promise<void> {
    await (await this.driver()).open();
  }

  async close(): Promise<void> {
    if (this.loaded) await (await this.loaded).close();
  }

  recoveredWorkspace(): Partial<KeyboardWorkspace> | null {
    const recovered = this.recovered;
    this.recovered = null;
    return recovered;
  }

  private requireWorkspace(): AtkKeyboardWorkspace {
    if (!this.current) throw new Error("Read the keyboard before changing it.");
    return this.current;
  }

  private publish(next: AtkKeyboardWorkspace): Partial<KeyboardWorkspace> {
    this.current = next;
    return { atk: next };
  }

  private patchState(patch: Partial<AtkKeyboardState>, statusPatch: Partial<KeyboardStatus> = {}): Partial<KeyboardWorkspace> {
    const prev = this.requireWorkspace();
    const state = { ...prev.state, ...patch };
    const status = { ...prev.status, ...statusPatch, atk: state };
    this.lastStatus = status;
    return this.publish({ ...prev, state, status });
  }

  async readIdentity(): Promise<KeyboardIdentityView> {
    const status = await (await this.driver()).readStatus();
    this.lastStatus = status;
    return {
      brand: status.brand,
      name: status.name,
      boardId: null,
      capabilities: null,
      firmwareVersion: status.firmwareVersion,
      appVersion: null,
      pcbVersion: null,
      serial: status.serial,
    };
  }

  async readPolling(): Promise<KeyboardPollingView> {
    const status = this.lastStatus ?? await (await this.driver()).readStatus();
    this.lastStatus = status;
    return {
      currentHz: status.pollingRateHz ?? null,
      supportedHz: [...(status.supportedPollingRates ?? SUPPORTED_POLLING_RATES)],
    };
  }

  async setPollingRate(hz: number): Promise<KeyboardPollingView> {
    const confirmed = await (await this.driver()).setPollingRate(hz);
    if (this.current) this.patchState({ reportRate: confirmed }, { pollingRateHz: confirmed });
    return {
      currentHz: confirmed,
      supportedHz: [...SUPPORTED_POLLING_RATES],
    };
  }

  private async refresh(): Promise<Partial<KeyboardWorkspace>> {
    const product = this.product;
    if (!product) throw new Error("This is not a catalogued ATK keyboard.");
    const driver = await this.driver();
    // On first connect, readIdentity() already read status; subsequent refreshes re-read from hardware.
    const status = this.current === null && this.lastStatus !== null
      ? this.lastStatus
      : await driver.readStatus();
    this.lastStatus = status;
    const state = status.atk ?? fallbackAtkState(product.productId);
    const capabilities = atkCapabilities(product, state, status.firmwareVersion);

    let keymap: number[] | null = this.current?.keymap ? [...this.current.keymap] : null;
    if (capabilities.supportsKeymapRead) {
      try {
        keymap = await driver.readKeymap();
      } catch {
        keymap = null;
      }
    }

    return this.publish({
      product,
      capabilities,
      status,
      state,
      keymap,
      keyTravel: this.current?.keyTravel ?? {},
      zoneLights: this.current?.zoneLights ?? {},
      keyLights: this.current?.keyLights ?? {},
      advancedKeys: this.current?.advancedKeys ?? {},
      lastTapDanceNote: this.current?.lastTapDanceNote ?? null,
    });
  }

  private checkMatrixKey(row: number, col: number): void {
    const { capabilities } = this.requireWorkspace();
    if (!Number.isInteger(row) || !Number.isInteger(col) || row < 0 || col < 0) {
      throw new RangeError("Key row and column must be non-negative integers.");
    }
    if (capabilities.rows !== null && row >= capabilities.rows) {
      throw new RangeError(`Row ${row} is outside this keyboard's ${capabilities.rows} rows.`);
    }
    if (capabilities.cols !== null && col >= capabilities.cols) {
      throw new RangeError(`Column ${col} is outside this keyboard's ${capabilities.cols} columns.`);
    }
  }

  async command(command: KeyboardCommand): Promise<Partial<KeyboardWorkspace>> {
    if (command.kind === "refresh") return this.refresh();
    if (!isAtkCommand(command)) throw new Error("This command is only for a different keyboard brand.");

    const driver = await this.driver();
    switch (command.kind) {
      case "atkPolling": {
        if (!SUPPORTED_POLLING_RATES.includes(command.hz)) {
          throw new RangeError(`Unsupported ATK polling rate: ${command.hz} Hz.`);
        }
        const confirmed = await driver.setReportRate(command.hz);
        return this.patchState({ reportRate: confirmed }, { pollingRateHz: confirmed });
      }

      case "atkSleep": {
        if (command.seconds !== ATK_SLEEP_NEVER) {
          const minutes = Math.round(command.seconds / 60);
          if (!Number.isInteger(command.seconds) || minutes < 1 || minutes > 255) {
            throw new RangeError("Sleep timer must be 1 to 255 minutes, or Never.");
          }
        }
        const confirmed = await driver.setSleep(command.seconds);
        return this.patchState({ sleepSeconds: confirmed });
      }

      case "atkDeadZone": {
        assertMmInRange(command.zone.top, 0, ATK_MAX_DEAD_ZONE_MM, "Top dead zone");
        assertMmInRange(command.zone.bottom, 0, ATK_MAX_DEAD_ZONE_MM, "Bottom dead zone");
        const confirmed = await driver.setDeadZone(command.zone);
        return this.patchState({ deadZone: confirmed });
      }

      case "atkFeature": {
        if (command.change.nkro !== undefined && (!Number.isInteger(command.change.nkro) || command.change.nkro < 0 || command.change.nkro > 2)) {
          throw new RangeError("NKRO mode must be 0, 1, or 2.");
        }
        if (command.change.rgbArea !== undefined) assertByte(command.change.rgbArea, "RGB area");
        const confirmed = await driver.setFeature(command.change);
        return this.patchState({ feature: confirmed });
      }

      case "atkFlag": {
        const confirmed = await driver.setFlag(command.flag, command.enabled);
        if (command.flag === "gameMode") return this.patchState({ gameMode: confirmed });
        if (command.flag === "aiMatch") return this.patchState({ aiMatch: confirmed });
        return this.patchState({ bottomOptimize: confirmed });
      }

      case "atkLight": {
        assertByte(command.config.effect, "Effect");
        assertByte(command.config.speed, "Speed");
        assertByte(command.config.brightness, "Brightness");
        assertRgb(command.config.color);
        const confirmed = await driver.setLightConfig(command.config);
        return this.patchState({ light: confirmed });
      }

      case "atkReadZoneLight": {
        assertZone(command.zone);
        const prev = this.requireWorkspace();
        let light = null;
        try {
          light = await driver.readZoneLight(command.zone);
        } catch {
          light = null;
        }
        return this.publish({
          ...prev,
          zoneLights: { ...prev.zoneLights, [command.zone]: light },
        });
      }

      case "atkZoneLight": {
        assertZone(command.zone);
        assertByte(command.light.effect, "Effect");
        assertByte(command.light.brightness, "Brightness");
        assertByte(command.light.speed, "Speed");
        assertRgb(command.light.color);
        const prev = this.requireWorkspace();
        const confirmed = await driver.setZoneLight(command.zone, command.light);
        return this.publish({
          ...prev,
          zoneLights: { ...prev.zoneLights, [command.zone]: confirmed },
        });
      }

      case "atkReadKeyLight": {
        assertByte(command.key, "Key index");
        const prev = this.requireWorkspace();
        const confirmed = await driver.readKeyLight(command.key);
        return this.publish({
          ...prev,
          keyLights: { ...prev.keyLights, [confirmed.key]: confirmed.color },
        });
      }

      case "atkKeyLight": {
        if (command.keys.length === 0) throw new RangeError("Select at least one key.");
        for (const key of command.keys) assertByte(key, "Key index");
        assertRgb(command.color);
        const prev = this.requireWorkspace();
        const keyLights = { ...prev.keyLights };
        for (const key of command.keys) {
          const confirmed = await driver.setKeyLight(key, command.color);
          keyLights[confirmed.key] = confirmed.color;
          this.recovered = { atk: { ...this.requireWorkspace(), keyLights } };
        }
        this.recovered = null;
        return this.publish({ ...this.requireWorkspace(), keyLights });
      }

      case "atkReadKey": {
        this.checkMatrixKey(command.row, command.col);
        const travelMm = await driver.readKeyTravel(command.row, command.col);
        const rapidTrigger = await driver.readKeyRapidTrigger(command.row, command.col);
        const prev = this.requireWorkspace();
        return this.publish({
          ...prev,
          keyTravel: { ...prev.keyTravel, [atkKeyId(command.row, command.col)]: { travelMm, rapidTrigger } },
        });
      }

      case "atkReadAllKeys": {
        const prev = this.requireWorkspace();
        const { rows, cols } = prev.capabilities;
        if (rows === null || cols === null) {
          throw new Error("This keyboard's matrix size is not catalogued.");
        }
        const keyTravel: Record<string, AtkKeyTravelEntry> = { ...prev.keyTravel };
        for (let row = 0; row < rows; row += 1) {
          for (let col = 0; col < cols; col += 1) {
            const index = atkKeyIndex(row, col, cols);
            if (prev.keymap && prev.keymap[index] === 0) continue;
            const travelMm = await driver.readKeyTravel(row, col);
            const rapidTrigger = await driver.readKeyRapidTrigger(row, col);
            keyTravel[atkKeyId(row, col)] = { travelMm, rapidTrigger };
          }
        }
        return this.publish({ ...prev, keyTravel });
      }

      case "atkSetTravel": {
        if (command.keys.length === 0) throw new RangeError("Select at least one key.");
        if (command.travelMm === undefined && command.rapidTrigger === undefined) {
          throw new RangeError("Provide an actuation point or rapid trigger update.");
        }
        const prev = this.requireWorkspace();
        const limits = prev.state.travelLimits;
        const tMin = limits && limits.travelMax > 0 ? limits.travelMin : ATK_DEFAULT_TRAVEL_BOUNDS.travelMin;
        const tMax = limits && limits.travelMax > 0 ? limits.travelMax : ATK_DEFAULT_TRAVEL_BOUNDS.travelMax;
        const rtMin = limits && limits.rtMax > 0 ? limits.rtMin : ATK_DEFAULT_TRAVEL_BOUNDS.rtMin;
        const rtMax = limits && limits.rtMax > 0 ? limits.rtMax : ATK_DEFAULT_TRAVEL_BOUNDS.rtMax;

        if (command.travelMm !== undefined) {
          assertMmInRange(command.travelMm, tMin, tMax, "Actuation point");
        }
        if (command.rapidTrigger !== undefined) {
          assertMmInRange(command.rapidTrigger.press, rtMin, rtMax, "Rapid trigger press");
          assertMmInRange(command.rapidTrigger.release, rtMin, rtMax, "Rapid trigger release");
        }
        for (const { row, col } of command.keys) this.checkMatrixKey(row, col);

        const keyTravel: Record<string, AtkKeyTravelEntry> = { ...prev.keyTravel };
        for (const { row, col } of command.keys) {
          const id = atkKeyId(row, col);
          const existing = keyTravel[id] ?? {
            travelMm: await driver.readKeyTravel(row, col),
            rapidTrigger: await driver.readKeyRapidTrigger(row, col),
          };
          const nextTravel = command.travelMm !== undefined
            ? await driver.setKeyTravel(row, col, command.travelMm)
            : existing.travelMm;
          const nextRt = command.rapidTrigger !== undefined
            ? await driver.setKeyRapidTrigger(row, col, command.rapidTrigger)
            : existing.rapidTrigger;
          keyTravel[id] = { travelMm: nextTravel, rapidTrigger: nextRt };
          this.recovered = { atk: { ...this.requireWorkspace(), keyTravel } };
        }
        this.recovered = null;
        return this.publish({ ...this.requireWorkspace(), keyTravel });
      }

      case "atkReadAdvanced": {
        assertAdvancedSlot(command.index);
        const prev = this.requireWorkspace();
        const entry = await driver.readAdvancedKey(command.index);
        return this.publish({
          ...prev,
          advancedKeys: { ...prev.advancedKeys, [command.index]: entry },
        });
      }

      case "atkReadAllAdvanced": {
        const prev = this.requireWorkspace();
        const advancedKeys = { ...prev.advancedKeys };
        for (let index = 0; index < ATK_ADVANCED_SLOTS; index += 1) {
          advancedKeys[index] = await driver.readAdvancedKey(index);
        }
        return this.publish({ ...prev, advancedKeys });
      }

      case "atkSetAdvanced": {
        assertAdvancedSlot(command.index);
        if (command.write.point !== undefined) {
          assertMmInRange(command.write.point, 0, ATK_DEFAULT_TRAVEL_BOUNDS.travelMax, "Trigger point");
        }
        const prev = this.requireWorkspace();
        const confirmed = await driver.setAdvancedKey(command.index, command.write);
        return this.publish({
          ...prev,
          advancedKeys: { ...prev.advancedKeys, [command.index]: confirmed },
        });
      }

      case "atkClearAdvanced": {
        assertAdvancedSlot(command.index);
        const prev = this.requireWorkspace();
        const confirmed = await driver.clearAdvancedKey(command.index);
        return this.publish({
          ...prev,
          advancedKeys: { ...prev.advancedKeys, [command.index]: confirmed },
        });
      }

      case "atkSetMt": {
        assertAdvancedSlot(command.index);
        assertByte(command.tap, "Tap key");
        assertByte(command.hold, "Hold key");
        if (!Number.isInteger(command.delayMs) || command.delayMs < 0 || command.delayMs > 0xffff) {
          throw new RangeError("Mod-tap delay must be 0 to 65535 ms.");
        }
        await driver.setMt(command.index, command.tap, command.hold, command.delayMs);
        return this.publish({
          ...this.requireWorkspace(),
          lastTapDanceNote: `MT slot ${command.index + 1}`,
        });
      }

      case "atkSetTgl": {
        assertAdvancedSlot(command.index);
        assertByte(command.key, "Toggle key");
        if (!Number.isInteger(command.delayMs) || command.delayMs < 0 || command.delayMs > 0xffff) {
          throw new RangeError("Toggle delay must be 0 to 65535 ms.");
        }
        await driver.setTgl(command.index, command.key, command.delayMs);
        return this.publish({
          ...this.requireWorkspace(),
          lastTapDanceNote: `TGL slot ${command.index + 1}`,
        });
      }

      case "atkSetDks": {
        assertAdvancedSlot(command.index);
        if (command.codes.length === 0 || command.codes.length > 4) {
          throw new RangeError("DKS takes 1 to 4 key bindings.");
        }
        for (const code of command.codes) assertByte(code, "DKS keycode");
        assertMmInRange(command.top, 0, ATK_DEFAULT_TRAVEL_BOUNDS.travelMax, "DKS top point");
        assertMmInRange(command.bottom, 0, ATK_DEFAULT_TRAVEL_BOUNDS.travelMax, "DKS bottom point");
        await driver.setDks(command.index, command.codes, command.top, command.bottom);
        return this.publish({
          ...this.requireWorkspace(),
          lastTapDanceNote: `DKS slot ${command.index + 1}`,
        });
      }
    }
  }
}
