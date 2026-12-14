import {
  SONIX_CMD,
  SONIX_PACKET_BYTES,
  SONIX_REPORT_ID,
  SONIX_RF,
  SONIX_RF_CHUNK_BYTES,
  decodeSonixCommitSum,
  decodeSonixRfBatteryReply,
  encodeSonixKeymapTable,
  encodeSonixLightingPacket,
  encodeSonixMacroBlock,
  encodeSonixPerKeyTable,
  encodeSonixRfBatteryFrame,
  encodeSonixRfFrames,
  encodeSonixRfShort,
  encodeSonixSystemPacket,
  sonixControlPacket,
  sonixSum16,
  splitSonixPackets,
  verifySonixDescriptor,
  type SonixDescriptorMatch,
  type SonixKeyBinding,
  type SonixLightingSettings,
  type SonixMacroEvent,
  type SonixPerKeyColor,
  type SonixProduct,
  type SonixSystemSettings,
} from "./sonix-protocol.ts";
import type { KeyboardIdentityView } from "./types.ts";

export type SonixCommand =
  | { kind: "refresh" }
  | { kind: "sonixLighting"; lighting: SonixLightingSettings }
  | { kind: "sonixPerKeyRgb"; brightness: number; colors: readonly SonixPerKeyColor[] }
  | { kind: "sonixSystem"; system: SonixSystemSettings }
  | {
      kind: "sonixKeymap";
      normal: ReadonlyArray<{ slot: number; binding: SonixKeyBinding }>;
      fnLayer: ReadonlyArray<{ slot: number; binding: SonixKeyBinding }>;
      macros?: readonly (readonly SonixMacroEvent[])[];
    }
  | { kind: "sonixReadBattery" };

export interface SonixWorkspace {
  readonly product: SonixProduct;
  readonly descriptor: {
    readonly usagePage: number;
    readonly usage: number;
    readonly reportBytes: number;
  };
  readonly experimental: true;
  readonly testedOnHardware: false;
  readonly batteryPercent: number | null;
  readonly lighting: SonixLightingSettings;
  readonly system: SonixSystemSettings;
  readonly lastWriteSummary: string | null;
}

const DEFAULT_LIGHTING: SonixLightingSettings = {
  mode: 0x0b, // Rolling
  r: 255,
  g: 255,
  b: 255,
  rainbow: true,
  brightness: 5,
  speed: 3,
  direction: 0,
};

const DEFAULT_SYSTEM: SonixSystemSettings = {
  blockWin: false,
  blockAltF4: false,
  blockAltTab: false,
  fnToggle: false,
  sleep: 2,
  response: 2,
};

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));
const COMMAND_PAUSE_MS = 35;
const RF_ECHO_TIMEOUT_MS = 300;

/**
 * Experimental Sonix (VID 0x0C45) keyboard client for Ajazz AK820 Pro
 * wired (0xFF13 64B feature reports) and 2.4 GHz receiver (0xFF60 32B I/O).
 */
export class SonixKeyboardClient {
  readonly family = "sonix" as const;
  readonly brand: string;
  readonly device: HIDDevice;
  faulted = false;

  private readonly match: SonixDescriptorMatch | null;
  private readonly wait: (ms: number) => Promise<void>;
  private workspace: SonixWorkspace | null = null;
  private listening = false;
  private rfWaiter: ((frame: Uint8Array) => void) | null = null;

  constructor(device: HIDDevice, wait: (ms: number) => Promise<void> = sleep) {
    this.device = device;
    this.wait = wait;
    this.match = verifySonixDescriptor(device);
    this.brand = this.match?.product.brand ?? "Ajazz";
  }

  static isSupported(device: HIDDevice): boolean {
    return verifySonixDescriptor(device) !== null;
  }

  get name(): string {
    return this.match?.product.name ?? (this.device.productName || "Sonix keyboard");
  }

  private onInputReport = (event: HIDInputReportEvent): void => {
    if (event.device !== this.device) return;
    const data = new Uint8Array(event.data.buffer, event.data.byteOffset, event.data.byteLength).slice();
    this.rfWaiter?.(data);
  };

  async open(): Promise<void> {
    if (!this.match) {
      throw new Error("HID descriptor did not match expected Sonix usage page and report size.");
    }
    if (!this.device.opened) {
      await this.device.open();
    }
    if (this.match.product.transport === "receiver" && !this.listening) {
      this.device.addEventListener("inputreport", this.onInputReport);
      this.listening = true;
    }
  }

  async close(): Promise<void> {
    if (this.listening) {
      this.device.removeEventListener("inputreport", this.onInputReport);
      this.listening = false;
    }
    if (this.device.opened) {
      await this.device.close();
    }
  }

  private async wiredFeature(packet: Uint8Array, pauseMs = COMMAND_PAUSE_MS): Promise<void> {
    await this.wait(pauseMs);
    await this.device.sendFeatureReport(SONIX_REPORT_ID, new Uint8Array(packet));
  }

  private async wiredCommand(packet: Uint8Array): Promise<Uint8Array | null> {
    await this.wiredFeature(packet, COMMAND_PAUSE_MS);
    await this.wait(COMMAND_PAUSE_MS);
    try {
      const view = await this.device.receiveFeatureReport(SONIX_REPORT_ID);
      return new Uint8Array(view.buffer, view.byteOffset, view.byteLength);
    } catch {
      return null;
    }
  }

  private async wiredUploadTable(cmd: number, table: Uint8Array, what: string): Promise<void> {
    for (let attempt = 1; attempt <= 3; attempt++) {
      await this.wiredCommand(sonixControlPacket(SONIX_CMD.begin, 0, 0));
      await this.wiredCommand(sonixControlPacket(cmd, 0, table.length / SONIX_PACKET_BYTES));
      for (const pkt of splitSonixPackets(table)) {
        await this.wiredFeature(pkt, COMMAND_PAUSE_MS);
      }
      const reply = await this.wiredCommand(sonixControlPacket(SONIX_CMD.commit, 0, 0));
      const sum = reply ? decodeSonixCommitSum(reply) : null;
      if (sum === sonixSum16(table)) {
        await this.wiredCommand(sonixControlPacket(SONIX_CMD.save, 0, 0));
        return;
      }
      if (attempt < 3) await this.wait(200);
    }
    throw new Error(`Sonix keyboard did not confirm ${what} checksum.`);
  }

  private async rfSendAndWaitEcho(frame: Uint8Array): Promise<Uint8Array | null> {
    for (let attempt = 0; attempt < 3; attempt++) {
      let timer: ReturnType<typeof setTimeout> | undefined;
      const echo = new Promise<Uint8Array | null>((resolve) => {
        this.rfWaiter = (incoming) => {
          if (incoming.length >= 3 && incoming[0] === frame[0] && incoming[1] === frame[1] && incoming[2] === frame[2]) {
            this.rfWaiter = null;
            clearTimeout(timer);
            resolve(incoming);
          }
        };
        timer = setTimeout(() => {
          this.rfWaiter = null;
          resolve(null);
        }, RF_ECHO_TIMEOUT_MS);
      });
      await this.device.sendReport(SONIX_REPORT_ID, new Uint8Array(frame));
      const reply = await echo;
      if (reply) {
        await this.wait(2);
        return reply;
      }
    }
    return null;
  }

  private async rfSendFrames(frames: readonly Uint8Array[]): Promise<void> {
    for (const frame of frames) {
      const ack = await this.rfSendAndWaitEcho(frame);
      if (!ack) {
        throw new Error("Sonix 2.4 GHz receiver did not echo frame (wake keyboard and retry).");
      }
    }
  }

  private async readBatteryInternal(): Promise<number | null> {
    if (this.match?.product.transport !== "receiver") return null;
    const reply = await this.rfSendAndWaitEcho(encodeSonixRfBatteryFrame());
    return reply ? decodeSonixRfBatteryReply(reply) : null;
  }

  async readIdentity(): Promise<KeyboardIdentityView> {
    await this.open();
    const match = this.match!;
    const batteryPercent = match.product.transport === "receiver"
      ? await this.readBatteryInternal().catch(() => null)
      : null;

    this.workspace = {
      product: match.product,
      descriptor: {
        usagePage: match.usagePage,
        usage: match.usage,
        reportBytes: match.reportBytes,
      },
      experimental: true,
      testedOnHardware: false,
      batteryPercent,
      lighting: DEFAULT_LIGHTING,
      system: DEFAULT_SYSTEM,
      lastWriteSummary: null,
    };

    return {
      brand: match.product.brand,
      name: match.product.name,
      boardId: null,
      capabilities: null,
      firmwareVersion: null,
      appVersion: null,
      pcbVersion: `0x${match.usagePage.toString(16).toUpperCase()} (${match.reportBytes}B)`,
      serial: null,
    };
  }

  async command(command: SonixCommand): Promise<{ sonix: SonixWorkspace }> {
    if (!this.workspace) {
      await this.readIdentity();
    }
    const ws = this.workspace!;
    await this.open();

    switch (command.kind) {
      case "refresh": {
        const batteryPercent = ws.product.transport === "receiver"
          ? await this.readBatteryInternal().catch(() => null)
          : ws.batteryPercent;
        this.workspace = { ...ws, batteryPercent };
        return { sonix: this.workspace };
      }
      case "sonixReadBattery": {
        if (!ws.product.supportsBattery) throw new Error("Battery read is only supported on the 2.4 GHz receiver.");
        const batteryPercent = await this.readBatteryInternal();
        this.workspace = { ...ws, batteryPercent };
        return { sonix: this.workspace };
      }
      case "sonixLighting": {
        const pkt = encodeSonixLightingPacket(command.lighting);
        if (ws.product.transport === "receiver") {
          await this.rfSendFrames(encodeSonixRfFrames(SONIX_RF.lighting, encodeSonixRfShort(pkt)));
        } else {
          await this.wiredCommand(sonixControlPacket(SONIX_CMD.begin, 0, 1));
          await this.wiredCommand(sonixControlPacket(SONIX_CMD.lighting, 0, 1));
          await this.wiredCommand(pkt);
          await this.wiredCommand(sonixControlPacket(SONIX_CMD.commit, 0, 0));
          await this.wiredCommand(sonixControlPacket(SONIX_CMD.save, 0, 0));
        }
        this.workspace = {
          ...ws,
          lighting: { ...command.lighting },
          lastWriteSummary: `Sonix lighting mode 0x${command.lighting.mode.toString(16)}`,
        };
        return { sonix: this.workspace };
      }
      case "sonixPerKeyRgb": {
        if (!ws.product.supportsPerKeyRgb) {
          throw new Error("Per-key RGB is only supported over USB cable.");
        }
        const customLighting: SonixLightingSettings = { ...ws.lighting, mode: 0x80, brightness: command.brightness };
        const pkt = encodeSonixLightingPacket(customLighting);
        await this.wiredCommand(sonixControlPacket(SONIX_CMD.begin, 0, 1));
        await this.wiredCommand(sonixControlPacket(SONIX_CMD.lighting, 0, 1));
        await this.wiredCommand(pkt);
        await this.wiredCommand(sonixControlPacket(SONIX_CMD.commit, 0, 0));
        await this.wiredCommand(sonixControlPacket(SONIX_CMD.save, 0, 0));

        const table = encodeSonixPerKeyTable(command.colors);
        await this.wiredUploadTable(SONIX_CMD.keyColors, table, "per-key RGB");
        this.workspace = {
          ...ws,
          lighting: customLighting,
          lastWriteSummary: `Sonix per-key RGB (${command.colors.length} keys)`,
        };
        return { sonix: this.workspace };
      }
      case "sonixSystem": {
        const pkt = encodeSonixSystemPacket(command.system);
        if (ws.product.transport === "receiver") {
          await this.rfSendFrames(encodeSonixRfFrames(SONIX_RF.system, encodeSonixRfShort(pkt)));
        } else {
          let ok = false;
          for (let attempt = 0; attempt < 3; attempt++) {
            await this.wiredCommand(sonixControlPacket(SONIX_CMD.begin, 0, 0));
            await this.wiredCommand(sonixControlPacket(SONIX_CMD.system, 1, 1));
            await this.wait(COMMAND_PAUSE_MS);
            await this.wiredFeature(pkt, COMMAND_PAUSE_MS);
            await this.wait(COMMAND_PAUSE_MS);
            const reply = await this.wiredCommand(sonixControlPacket(SONIX_CMD.commit, 0, 0));
            if (reply && decodeSonixCommitSum(reply) === sonixSum16(pkt)) {
              ok = true;
              break;
            }
            await this.wait(200);
          }
          if (!ok) throw new Error("Sonix keyboard did not accept system settings.");
        }
        this.workspace = { ...ws, system: { ...command.system }, lastWriteSummary: "Sonix system settings" };
        return { sonix: this.workspace };
      }
      case "sonixKeymap": {
        const normalTable = encodeSonixKeymapTable(command.normal);
        const fnTable = encodeSonixKeymapTable(command.fnLayer);
        if (ws.product.transport === "receiver") {
          const frames: Uint8Array[] = [];
          if (command.macros) {
            const { block, dataLength } = encodeSonixMacroBlock(command.macros, SONIX_RF_CHUNK_BYTES);
            frames.push(...encodeSonixRfFrames(SONIX_RF.macros, block, dataLength % SONIX_RF_CHUNK_BYTES));
          }
          frames.push(...encodeSonixRfFrames(SONIX_RF.keymap, normalTable));
          frames.push(...encodeSonixRfFrames(SONIX_RF.keymapFn, fnTable));
          await this.rfSendFrames(frames);
        } else {
          if (command.macros) {
            const { block } = encodeSonixMacroBlock(command.macros, SONIX_PACKET_BYTES);
            let macroOk = false;
            for (let attempt = 0; attempt < 3; attempt++) {
              await this.wiredCommand(sonixControlPacket(SONIX_CMD.macroErase, 0, 0));
              await this.wiredCommand(sonixControlPacket(SONIX_CMD.macroData, 0, block.length / SONIX_PACKET_BYTES));
              await this.wait(30);
              for (const pkt of splitSonixPackets(block)) {
                await this.wiredFeature(pkt, COMMAND_PAUSE_MS);
              }
              await this.wait(30);
              const reply = await this.wiredCommand(sonixControlPacket(SONIX_CMD.commit, 0, 0));
              if (reply && decodeSonixCommitSum(reply) === sonixSum16(block)) {
                macroOk = true;
                break;
              }
            }
            if (!macroOk) throw new Error("Sonix keyboard did not accept macro block.");
          }
          await this.wiredUploadTable(SONIX_CMD.keymap, normalTable, "normal keymap");
          await this.wiredUploadTable(SONIX_CMD.keymapFn, fnTable, "Fn keymap");
        }
        this.workspace = {
          ...ws,
          lastWriteSummary: `Sonix keymap (${command.normal.length} keys${command.macros ? `, ${command.macros.length} macros` : ""})`,
        };
        return { sonix: this.workspace };
      }
      default:
        throw new Error("Unsupported Sonix command.");
    }
  }
}
