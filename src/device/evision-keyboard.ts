import {
  EVISION_REPORT_ID,
  EVISION_V2_CMD,
  EVISION_V2_CONFIG_BYTES,
  EVISION_V2_TABLE_BYTES,
  decodeEvisionResponse,
  decodeEvisionV2Capabilities,
  decodeEvisionV2Config29,
  encodeEvisionPacket,
  encodeEvisionV1Begin,
  encodeEvisionV1CustomColorPackets,
  encodeEvisionV1End,
  encodeEvisionV1ModeEx,
  encodeEvisionV2Config29,
  encodeEvisionV2CustomColors,
  encodeEvisionV2Keymap,
  encodeEvisionV2MacroBlock,
  encodeEvisionV2ReadRequests,
  encodeEvisionV2WritePackets,
  evisionDefaultConfig29,
  toWebHidEvisionReport,
  verifyEvisionDescriptor,
  type EvisionDescriptorMatch,
  type EvisionKeyBinding,
  type EvisionMacroStep,
  type EvisionPerKeyColor,
  type EvisionProduct,
  type EvisionV2Capabilities,
  type EvisionV2LightingSettings,
  type EvisionV2SystemSettings,
} from "./evision-protocol.ts";
import type { KeyboardIdentityView } from "./types.ts";

export type EvisionCommand =
  | { kind: "refresh" }
  | { kind: "evisionLighting"; lighting: EvisionV2LightingSettings }
  | { kind: "evisionSystem"; system: EvisionV2SystemSettings }
  | { kind: "evisionPerKeyRgb"; entries: readonly EvisionPerKeyColor[]; activateCustom?: boolean }
  | { kind: "evisionKeymap"; entries: ReadonlyArray<{ slot: number; binding: EvisionKeyBinding }> }
  | { kind: "evisionMacros"; macros: readonly (readonly EvisionMacroStep[])[] };

export interface EvisionWorkspace {
  readonly product: EvisionProduct;
  readonly descriptor: {
    readonly usagePage: number;
    readonly usage: number;
    readonly payloadBytes: number;
  };
  readonly experimental: true;
  readonly testedOnHardware: false;
  readonly capabilities: EvisionV2Capabilities | null;
  readonly writable: boolean;
  readonly writeWarning: string | null;
  readonly lighting: EvisionV2LightingSettings;
  readonly system: EvisionV2SystemSettings;
  readonly lastWriteSummary: string | null;
}

const DEFAULT_LIGHTING: EvisionV2LightingSettings = {
  mode: 0x01,
  brightness: 4,
  speed: 3,
  direction: 0,
  rainbow: true,
  r: 255,
  g: 255,
  b: 255,
};

const DEFAULT_SYSTEM: EvisionV2SystemSettings = {
  pollingRateHz: 1000,
  blockWin: false,
  nkro: true,
  swapWasd: false,
  fnToggle: false,
  debounce: 2,
};

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));
const REPLY_TIMEOUT_MS = 1000;

/**
 * Experimental EVision (VID 0x320F / 0x3299 / 0x0C45 on 0xFF1C) keyboard client.
 *
 * Verifies HID usage page 0xFF1C and 63-byte report 0x04 size before any I/O.
 * On V2 boards, performs read-only capabilities (`0x03`) and config (`0x05`)
 * queries on connect before allowing any write.
 */
export class EvisionKeyboardClient {
  readonly family = "evision" as const;
  readonly brand: string;
  readonly device: HIDDevice;
  faulted = false;

  private readonly match: EvisionDescriptorMatch | null;
  private readonly wait: (ms: number) => Promise<void>;
  private workspace: EvisionWorkspace | null = null;
  private rawConfig29: Uint8Array = evisionDefaultConfig29();
  private listening = false;
  private pending: ((raw: Uint8Array) => void) | null = null;

  constructor(device: HIDDevice, wait: (ms: number) => Promise<void> = sleep) {
    this.device = device;
    this.wait = wait;
    this.match = verifyEvisionDescriptor(device);
    this.brand = this.match?.product.brand ?? "EVision";
  }

  static isSupported(device: HIDDevice): boolean {
    return verifyEvisionDescriptor(device) !== null;
  }

  get name(): string {
    return this.match?.product.name ?? (this.device.productName || "EVision keyboard");
  }

  private onInputReport = (event: HIDInputReportEvent): void => {
    if (event.device !== this.device || event.reportId !== EVISION_REPORT_ID) return;
    const raw = new Uint8Array(event.data.buffer, event.data.byteOffset, event.data.byteLength).slice();
    this.pending?.(raw);
  };

  async open(): Promise<void> {
    if (!this.match) {
      throw new Error("HID descriptor did not match expected EVision 0xFF1C / report 0x04 layout.");
    }
    if (!this.device.opened) {
      await this.device.open();
    }
    if (!this.listening) {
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

  private async transact(packet64: Uint8Array): Promise<ReturnType<typeof decodeEvisionResponse>> {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const expectedCmd = packet64[3]!;
    const expectedOffset = packet64[5]! | (packet64[6]! << 8);

    const replyPromise = new Promise<ReturnType<typeof decodeEvisionResponse>>((resolve, reject) => {
      this.pending = (raw) => {
        try {
          const decoded = decodeEvisionResponse(raw);
          if (decoded.cmd === expectedCmd && decoded.offset === expectedOffset) {
            this.pending = null;
            clearTimeout(timer);
            resolve(decoded);
          }
        } catch {
          // Ignore unrelated reports.
        }
      };
      timer = setTimeout(() => {
        this.pending = null;
        reject(new Error(`EVision keyboard did not respond to command 0x${expectedCmd.toString(16)}.`));
      }, REPLY_TIMEOUT_MS);
    });

    const { reportId, payload } = toWebHidEvisionReport(packet64);
    await this.device.sendReport(reportId, new Uint8Array(payload));
    const resp = await replyPromise;
    if (resp.status !== 0) {
      throw new Error(`EVision command 0x${expectedCmd.toString(16)} rejected (status 0x${resp.status.toString(16)}).`);
    }
    return resp;
  }

  private async readV2Block(cmd: number, offset: number, totalLen: number): Promise<Uint8Array> {
    const out = new Uint8Array(totalLen);
    let cursor = 0;
    for (const { packet, chunkLen } of encodeEvisionV2ReadRequests(cmd, offset, totalLen)) {
      const resp = await this.transact(packet);
      out.set(resp.data.subarray(0, chunkLen), cursor);
      cursor += chunkLen;
    }
    return out;
  }

  private async writeV2Block(cmd: number, offset: number, data: Uint8Array): Promise<void> {
    for (const pkt of encodeEvisionV2WritePackets(cmd, offset, data)) {
      await this.transact(pkt);
    }
  }

  private async readV2State(): Promise<{
    capabilities: EvisionV2Capabilities | null;
    lighting: EvisionV2LightingSettings;
    system: EvisionV2SystemSettings;
    writable: boolean;
    writeWarning: string | null;
  }> {
    try {
      const capsRaw = await this.readV2Block(EVISION_V2_CMD.readCapabilities, 0, 7);
      const capabilities = decodeEvisionV2Capabilities(capsRaw);
      const cfgRaw = await this.readV2Block(EVISION_V2_CMD.readConfig, 0, EVISION_V2_CONFIG_BYTES);
      this.rawConfig29 = cfgRaw;
      const decoded = decodeEvisionV2Config29(cfgRaw);
      return {
        capabilities,
        lighting: decoded.lighting,
        system: decoded.system,
        writable: true,
        writeWarning: null,
      };
    } catch (error) {
      return {
        capabilities: null,
        lighting: DEFAULT_LIGHTING,
        system: DEFAULT_SYSTEM,
        writable: false,
        writeWarning: `Read-only EVision V2 identification failed (${error instanceof Error ? error.message : String(error)}); writes blocked.`,
      };
    }
  }

  async readIdentity(): Promise<KeyboardIdentityView> {
    await this.open();
    const match = this.match!;
    let capabilities: EvisionV2Capabilities | null = null;
    let lighting = DEFAULT_LIGHTING;
    let system = DEFAULT_SYSTEM;
    let writable = true;
    let writeWarning: string | null = match.product.protocol === "v1"
      ? "EVision V1 is write-only; current board state cannot be read back."
      : null;

    if (match.product.protocol === "v2") {
      const state = await this.readV2State();
      capabilities = state.capabilities;
      lighting = state.lighting;
      system = state.system;
      writable = state.writable;
      writeWarning = state.writeWarning;
    }

    this.workspace = {
      product: match.product,
      descriptor: {
        usagePage: match.usagePage,
        usage: match.usage,
        payloadBytes: match.payloadBytes,
      },
      experimental: true,
      testedOnHardware: false,
      capabilities,
      writable,
      writeWarning,
      lighting,
      system,
      lastWriteSummary: null,
    };

    return {
      brand: match.product.brand,
      name: match.product.name,
      boardId: capabilities ? capabilities.mapSize : null,
      capabilities: null,
      firmwareVersion: null,
      appVersion: null,
      pcbVersion: `${match.product.protocol.toUpperCase()} · 0x${match.usagePage.toString(16).toUpperCase()}`,
      serial: null,
    };
  }

  async command(command: EvisionCommand): Promise<{ evision: EvisionWorkspace }> {
    if (!this.workspace) {
      await this.readIdentity();
    }
    const ws = this.workspace!;
    await this.open();

    if (command.kind === "refresh") {
      if (ws.product.protocol === "v2") {
        const state = await this.readV2State();
        this.workspace = {
          ...ws,
          capabilities: state.capabilities,
          lighting: state.lighting,
          system: state.system,
          writable: state.writable,
          writeWarning: state.writeWarning,
        };
      }
      return { evision: this.workspace! };
    }

    if (!ws.writable) {
      throw new Error(ws.writeWarning ?? "Writes are blocked until read-only EVision identification succeeds.");
    }

    if (ws.product.protocol === "v1") {
      switch (command.kind) {
        case "evisionLighting": {
          await this.transact(encodeEvisionV1Begin());
          await this.transact(encodeEvisionV1ModeEx(command.lighting));
          await this.transact(encodeEvisionV1End());
          this.workspace = {
            ...ws,
            lighting: { ...command.lighting },
            lastWriteSummary: `EVision V1 lighting mode 0x${command.lighting.mode.toString(16)}`,
          };
          return { evision: this.workspace };
        }
        case "evisionPerKeyRgb": {
          const buf = encodeEvisionV2CustomColors(command.entries, ws.product.ledSlots);
          await this.transact(encodeEvisionV1Begin());
          for (const pkt of encodeEvisionV1CustomColorPackets(buf)) {
            await this.transact(pkt);
          }
          await this.transact(encodeEvisionV1End());
          this.workspace = { ...ws, lastWriteSummary: `EVision V1 per-key RGB (${command.entries.length} keys)` };
          return { evision: this.workspace };
        }
        default:
          throw new Error("EVision V1 only supports lighting modes and per-key RGB.");
      }
    }

    // EVision V2
    switch (command.kind) {
      case "evisionLighting": {
        const nextCfg = encodeEvisionV2Config29(command.lighting, ws.system, this.rawConfig29);
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.begin));
        await this.writeV2Block(EVISION_V2_CMD.writeConfig, 0, nextCfg);
        await this.wait(10);
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.end));
        this.rawConfig29 = nextCfg;
        this.workspace = {
          ...ws,
          lighting: { ...command.lighting },
          lastWriteSummary: `EVision V2 lighting mode 0x${command.lighting.mode.toString(16)}`,
        };
        return { evision: this.workspace };
      }
      case "evisionSystem": {
        if (!ws.product.supportsSystem) throw new Error("System settings are not supported on this EVision model.");
        const nextCfg = encodeEvisionV2Config29(ws.lighting, command.system, this.rawConfig29);
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.begin));
        await this.writeV2Block(EVISION_V2_CMD.writeConfig, 0, nextCfg);
        await this.wait(10);
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.end));
        this.rawConfig29 = nextCfg;
        this.workspace = { ...ws, system: { ...command.system }, lastWriteSummary: "EVision V2 system settings" };
        return { evision: this.workspace };
      }
      case "evisionPerKeyRgb": {
        const rgbTable = encodeEvisionV2CustomColors(command.entries, ws.product.ledSlots);
        let nextLighting = ws.lighting;
        let nextCfg: Uint8Array | null = null;
        if (command.activateCustom !== false) {
          nextLighting = { ...ws.lighting, mode: 0x14 };
          nextCfg = encodeEvisionV2Config29(nextLighting, ws.system, this.rawConfig29);
        }
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.begin));
        if (nextCfg) {
          await this.writeV2Block(EVISION_V2_CMD.writeConfig, 0, nextCfg);
        }
        await this.writeV2Block(EVISION_V2_CMD.writeCustomColors, 0, rgbTable);
        await this.wait(10);
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.end));
        if (nextCfg) this.rawConfig29 = nextCfg;
        this.workspace = {
          ...ws,
          lighting: nextLighting,
          lastWriteSummary: `EVision V2 per-key RGB (${command.entries.length} keys)`,
        };
        return { evision: this.workspace };
      }
      case "evisionKeymap": {
        if (!ws.product.supportsRemap) throw new Error("Keymap remap is not supported on this EVision model.");
        let baseKeymap: Uint8Array;
        try {
          baseKeymap = await this.readV2Block(EVISION_V2_CMD.readDefaultKeymap, 0, EVISION_V2_TABLE_BYTES);
        } catch {
          baseKeymap = new Uint8Array(EVISION_V2_TABLE_BYTES);
        }
        const table = encodeEvisionV2Keymap(command.entries, baseKeymap);
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.begin));
        await this.writeV2Block(EVISION_V2_CMD.writeKeymap, 0, table);
        await this.wait(10);
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.end));
        this.workspace = { ...ws, lastWriteSummary: `EVision V2 keymap (${command.entries.length} entries)` };
        return { evision: this.workspace };
      }
      case "evisionMacros": {
        if (!ws.product.supportsMacros) throw new Error("Macros are not supported on this EVision model.");
        const block = encodeEvisionV2MacroBlock(command.macros);
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.begin));
        await this.writeV2Block(EVISION_V2_CMD.writeMacros, 0, block);
        await this.wait(10);
        await this.transact(encodeEvisionPacket(EVISION_V2_CMD.end));
        this.workspace = { ...ws, lastWriteSummary: `EVision V2 macros (${command.macros.length} slots)` };
        return { evision: this.workspace };
      }
      default:
        throw new Error("Unsupported EVision command.");
    }
  }
}
