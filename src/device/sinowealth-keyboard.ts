import {
  decode10cProbeResponse,
  encode10cDirectRgbReport,
  encode10cProbeReport,
  encodeRkKeymapReports,
  encodeRkLightingReport,
  encodeRkPerKeyReports,
  encodeThor300CommitReport,
  encodeThor300ModeReports,
  encodeThor300SingleLedReport,
  toWebHidFeatureReport,
  verifySinowealthDescriptor,
  type RkKeymapEntry,
  type RkLightingSettings,
  type RkPerKeyRgbEntry,
  type SinowealthDescriptorMatch,
  type SinowealthProduct,
  type Thor300LightingSettings,
} from "./sinowealth-protocol.ts";
import type { KeyboardIdentityView } from "./types.ts";

export type SinowealthCommand =
  | { kind: "refresh" }
  | { kind: "sinowealthRkLighting"; lighting: RkLightingSettings }
  | { kind: "sinowealthRkPerKeyRgb"; entries: readonly RkPerKeyRgbEntry[] }
  | { kind: "sinowealthRkKeymap"; entries: readonly RkKeymapEntry[] }
  | { kind: "sinowealth10cDirectRgb"; colors: ReadonlyArray<{ r: number; g: number; b: number }> }
  | { kind: "sinowealthThor300Lighting"; lighting: Thor300LightingSettings }
  | { kind: "sinowealthThor300PerKeyRgb"; entries: ReadonlyArray<{ keyIndex: number; r: number; g: number; b: number }> };

export interface SinowealthWorkspace {
  readonly product: SinowealthProduct;
  readonly descriptor: {
    readonly usagePage: number;
    readonly usage: number;
    readonly reportId: number;
    readonly payloadBytes: number;
  };
  readonly experimental: true;
  readonly testedOnHardware: false;
  readonly probedModelId: number | null;
  readonly probedModelName: string | null;
  /** False when a shared PID (e.g. 0x010C) returned an unknown model ID or failed read-only probe. */
  readonly writable: boolean;
  readonly writeWarning: string | null;
  readonly rkLighting: RkLightingSettings | null;
  readonly thorLighting: Thor300LightingSettings | null;
  readonly lastWriteSummary: string | null;
}

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Experimental Sinowealth (VID 0x258A) keyboard client.
 *
 * Performs read-only HID descriptor verification (usage page + report sizes)
 * and, for PID 0x010C, a read-only 0x82 model probe before allowing any write.
 */
export class SinowealthKeyboardClient {
  readonly family = "sinowealth" as const;
  readonly brand: string;
  readonly device: HIDDevice;
  faulted = false;

  private readonly match: SinowealthDescriptorMatch | null;
  private readonly wait: (ms: number) => Promise<void>;
  private workspace: SinowealthWorkspace | null = null;

  constructor(device: HIDDevice, wait: (ms: number) => Promise<void> = sleep) {
    this.device = device;
    this.wait = wait;
    this.match = verifySinowealthDescriptor(device);
    this.brand = this.match?.product.brand ?? "Sinowealth";
  }

  static isSupported(device: HIDDevice): boolean {
    return verifySinowealthDescriptor(device) !== null;
  }

  get name(): string {
    return this.workspace?.probedModelName
      ?? this.match?.product.name
      ?? (this.device.productName || "Sinowealth keyboard");
  }

  async open(): Promise<void> {
    if (!this.match) {
      throw new Error("HID descriptor did not match expected Sinowealth usage page and feature report size.");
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

  private async sendFeature(report: Uint8Array): Promise<void> {
    const { reportId, payload } = toWebHidFeatureReport(report);
    await this.device.sendFeatureReport(reportId, new Uint8Array(payload));
  }

  async readIdentity(): Promise<KeyboardIdentityView> {
    await this.open();
    const match = this.match!;
    let probedModelId: number | null = null;
    let probedModelName: string | null = null;
    let writable = match.product.variant !== "kbd16";
    let writeWarning: string | null = match.product.variant === "kbd16"
      ? "Sinowealth 0016 write commands are disabled (OpenRGB marks this PID unsafe across clones)."
      : match.product.ambiguousPid
        ? "Shared Sinowealth PID: verify keyboard model before applying writes."
        : null;

    if (match.product.variant === "kbd10c") {
      try {
        await this.sendFeature(encode10cProbeReport());
        await this.wait(10);
        const view = await this.device.receiveFeatureReport(0x06);
        const raw = new Uint8Array(view.buffer, view.byteOffset, view.byteLength);
        const decoded = decode10cProbeResponse(raw);
        probedModelId = decoded.modelId;
        probedModelName = decoded.model?.name ?? null;
        if (!decoded.model) {
          writable = false;
          writeWarning = `Unknown Sinowealth 010C model ID 0x${decoded.modelId.toString(16).padStart(2, "0")}; writes blocked for safety.`;
        } else {
          writeWarning = `Identified 010C model ${decoded.model.name} (0x${decoded.modelId.toString(16)}).`;
        }
      } catch (error) {
        writable = false;
        writeWarning = `Read-only 010C probe failed (${error instanceof Error ? error.message : String(error)}); writes blocked.`;
      }
    }

    this.workspace = {
      product: match.product,
      descriptor: {
        usagePage: match.usagePage,
        usage: match.usage,
        reportId: match.reportId,
        payloadBytes: match.payloadBytes,
      },
      experimental: true,
      testedOnHardware: false,
      probedModelId,
      probedModelName,
      writable,
      writeWarning,
      rkLighting: match.product.variant === "rk"
        ? { mode: 1, brightness: 5, speed: 3, r: 255, g: 255, b: 255, randomColors: true, sleep: 5 }
        : null,
      thorLighting: match.product.variant === "thor300"
        ? { mode: 0x10, brightness: 4, speed: 2, colorPreset: 7 }
        : null,
      lastWriteSummary: null,
    };

    return {
      brand: probedModelName ? match.product.brand : this.brand,
      name: probedModelName ?? match.product.name,
      boardId: probedModelId,
      capabilities: null,
      firmwareVersion: null,
      appVersion: null,
      pcbVersion: `0x${match.usagePage.toString(16).toUpperCase()}:rep0x${match.reportId.toString(16)}`,
      serial: null,
    };
  }

  async command(command: SinowealthCommand): Promise<{ sinowealth: SinowealthWorkspace }> {
    if (!this.workspace) {
      await this.readIdentity();
    }
    const ws = this.workspace!;
    if (command.kind === "refresh") {
      return { sinowealth: ws };
    }
    if (!ws.writable) {
      throw new Error(ws.writeWarning ?? "Writes are disabled for this unverified Sinowealth device.");
    }
    await this.open();

    switch (command.kind) {
      case "sinowealthRkLighting": {
        if (ws.product.variant !== "rk") throw new Error("RK lighting is only supported on Sinowealth RK keyboards.");
        const report = encodeRkLightingReport(command.lighting);
        await this.sendFeature(report);
        this.workspace = { ...ws, rkLighting: { ...command.lighting }, lastWriteSummary: `RK mode ${command.lighting.mode}` };
        return { sinowealth: this.workspace };
      }
      case "sinowealthRkPerKeyRgb": {
        if (ws.product.variant !== "rk") throw new Error("RK per-key RGB is only supported on Sinowealth RK keyboards.");
        const packets = encodeRkPerKeyReports(command.entries);
        for (const pkt of packets) {
          await this.sendFeature(pkt);
        }
        this.workspace = { ...ws, lastWriteSummary: `RK per-key RGB (${command.entries.length} keys)` };
        return { sinowealth: this.workspace };
      }
      case "sinowealthRkKeymap": {
        if (ws.product.variant !== "rk") throw new Error("RK keymap is only supported on Sinowealth RK keyboards.");
        const packets = encodeRkKeymapReports(command.entries);
        for (const pkt of packets) {
          await this.sendFeature(pkt);
        }
        this.workspace = { ...ws, lastWriteSummary: `RK keymap (${command.entries.length} entries)` };
        return { sinowealth: this.workspace };
      }
      case "sinowealth10cDirectRgb": {
        if (ws.product.variant !== "kbd10c") throw new Error("Direct 010C RGB is only supported on Sinowealth 010C keyboards.");
        const report = encode10cDirectRgbReport(command.colors);
        await this.sendFeature(report);
        this.workspace = { ...ws, lastWriteSummary: `010C direct RGB (${command.colors.length} LEDs)` };
        return { sinowealth: this.workspace };
      }
      case "sinowealthThor300Lighting": {
        if (ws.product.variant !== "thor300") throw new Error("Thor 300 lighting is only supported on Sinowealth 0090 keyboards.");
        const [wake, set] = encodeThor300ModeReports(command.lighting);
        await this.sendFeature(wake);
        await this.sendFeature(set);
        this.workspace = { ...ws, thorLighting: { ...command.lighting }, lastWriteSummary: `Thor 300 mode ${command.lighting.mode}` };
        return { sinowealth: this.workspace };
      }
      case "sinowealthThor300PerKeyRgb": {
        if (ws.product.variant !== "thor300") throw new Error("Thor 300 per-key RGB is only supported on Sinowealth 0090 keyboards.");
        for (const entry of command.entries) {
          await this.sendFeature(encodeThor300SingleLedReport(entry.keyIndex, entry.r, entry.g, entry.b));
        }
        await this.sendFeature(encodeThor300CommitReport());
        this.workspace = { ...ws, lastWriteSummary: `Thor 300 per-key RGB (${command.entries.length} LEDs)` };
        return { sinowealth: this.workspace };
      }
      default:
        throw new Error("Unsupported Sinowealth command.");
    }
  }
}
