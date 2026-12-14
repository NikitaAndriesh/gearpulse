import {
  ATK_CHANNEL,
  ATK_COMMAND,
  ATK_CUSTOM_ID,
  ATK_REPORT_RATES,
  ATK_TAP_DANCE_PREFIX,
} from "@openmouse/keyboard-protocol/atk";
import { AtkKeyboardClient } from "../atk-keyboard.ts";

const ROWS = 5;
const COLS = 15;
const PRODUCT_ID = 0x105c; // MADLIONS MAD68 HE

const KEYMAP_68: readonly (readonly number[])[] = [
  [0x0029, 0x001e, 0x001f, 0x0020, 0x0021, 0x0022, 0x0023, 0x0024, 0x0025, 0x0026, 0x0027, 0x002d, 0x002e, 0x002a, 0x004c],
  [0x002b, 0x0014, 0x001a, 0x0008, 0x0015, 0x0017, 0x001c, 0x0018, 0x000c, 0x0012, 0x0013, 0x002f, 0x0030, 0x0031, 0x004a],
  [0x0039, 0x0004, 0x0016, 0x0007, 0x0009, 0x000a, 0x000b, 0x000d, 0x000e, 0x000f, 0x0033, 0x0034, 0x0000, 0x0028, 0x004b],
  [0x00e1, 0x0000, 0x001d, 0x001b, 0x0006, 0x0019, 0x0005, 0x0011, 0x0010, 0x0036, 0x0037, 0x0038, 0x00e5, 0x0052, 0x004e],
  [0x00e0, 0x00e3, 0x00e2, 0x0000, 0x0000, 0x002c, 0x0000, 0x0000, 0x0000, 0x00e6, 0x5221, 0x00e4, 0x0050, 0x0051, 0x004f],
];

function u16Bytes(value: number): [number, number] {
  return [(value >> 8) & 0xff, value & 0xff];
}

/**
 * In-memory fake ATK HE board (`0x373B:0x105C`) for dev previews and unit tests.
 * Answers every command in `@openmouse/keyboard-protocol/atk`.
 */
export class FakeAtkBoard {
  readonly vendorId = 0x373b;
  readonly productId = PRODUCT_ID;
  readonly productName = "MADLIONS MAD68 HE (preview)";
  readonly collections = [{ usagePage: 0xff60, usage: 0x61, inputReports: [], outputReports: [], featureReports: [], children: [] }];
  opened = false;
  private readonly listeners = new Set<(event: HIDInputReportEvent) => void>();
  private readonly keymapBytes = new Uint8Array(ROWS * COLS * 2);
  private readonly travel = new Map<string, number>();
  private readonly rt = new Map<string, { enabled: number; release: number; press: number }>();
  private readonly keyLights = new Map<number, [number, number, number]>();
  private readonly zoneLights = new Map<number, number[]>();
  private readonly advanced = new Map<number, Uint8Array>();

  private deadZone = [20, 20]; // 0.020 mm
  private feature = [0, 0, 0, 0, 2, 0]; // nkro=2 (full), winLock=0
  private flags = new Map<number, number>([
    [ATK_CHANNEL.gameMode, 1],
    [ATK_CHANNEL.aiMatch, 0],
    [ATK_CHANNEL.bottomOptimize, 1],
  ]);
  private reportRateCode = 0; // 8000 Hz
  private sleepMinutes = 5;
  private light = [6, 0, 128, 0, 210, 255, 200, 1]; // effect 6, speed 128, cyan, brightness 200, colorful
  private readonly replyDelayMs: number;

  constructor(replyDelayMs = 0) {
    this.replyDelayMs = replyDelayMs;
    for (let r = 0; r < ROWS; r += 1) {
      for (let c = 0; c < COLS; c += 1) {
        const code = KEYMAP_68[r]![c]!;
        const idx = (r * COLS + c) * 2;
        this.keymapBytes[idx] = code >> 8;
        this.keymapBytes[idx + 1] = code & 0xff;
      }
    }
    // Pre-populate WASD with rapid trigger enabled for realistic display.
    for (const [r, c] of [[1, 2], [2, 1], [2, 2], [2, 3]] as const) {
      this.travel.set(`${r}:${c}`, 350);
      this.rt.set(`${r}:${c}`, { enabled: 1, release: 150, press: 150 });
    }
    // Pre-populate slot 0 with an SOCD pair (A and D).
    const slot0 = new Uint8Array(32);
    slot0.set([ATK_COMMAND.getKeyboardValue, ATK_CUSTOM_ID, ATK_CHANNEL.advancedKey, 0, 0, 1, 0, 2, 0, 0x01, 0xf4, 0, 1, 2, 1, 2, 3, 0]);
    this.advanced.set(0, slot0);
  }

  async open(): Promise<void> { this.opened = true; }
  async close(): Promise<void> { this.opened = false; }
  addEventListener(_type: string, listener: (event: HIDInputReportEvent) => void): void { this.listeners.add(listener); }
  removeEventListener(_type: string, listener: (event: HIDInputReportEvent) => void): void { this.listeners.delete(listener); }

  private emitReply(reply: Uint8Array): void {
    const dispatch = (): void => {
      const event = { device: this, reportId: 0, data: new DataView(reply.buffer) } as unknown as HIDInputReportEvent;
      this.listeners.forEach((listener) => listener(event));
    };
    if (this.replyDelayMs <= 0) queueMicrotask(dispatch);
    else setTimeout(dispatch, this.replyDelayMs);
  }

  async sendReport(_reportId: number, data: BufferSource): Promise<void> {
    const req = new Uint8Array(data as ArrayBuffer);
    const reply = new Uint8Array(32);
    reply[0] = req[0]!;

    if (req[0] === ATK_COMMAND.getProtocolVersion) {
      reply[1] = 0x00;
      reply[2] = 0x09;
      this.emitReply(reply);
      return;
    }

    if (req[0] === ATK_COMMAND.keymapGetBuffer) {
      const offset = (req[1]! << 8) | req[2]!;
      const len = req[3]!;
      reply[1] = req[1]!;
      reply[2] = req[2]!;
      reply[3] = len;
      for (let i = 0; i < len; i += 1) reply[4 + i] = this.keymapBytes[offset + i] ?? 0;
      this.emitReply(reply);
      return;
    }

    if (req[0] === ATK_COMMAND.lightingGetValue) {
      reply[1] = req[1]!;
      reply.set(this.light, 2);
      this.emitReply(reply);
      return;
    }

    if (req[0] === ATK_COMMAND.lightingSetValue) {
      this.light = [...req.slice(2, 10)];
      reply.set(req.slice(0, 10));
      this.emitReply(reply);
      return;
    }

    if (req[0] === ATK_TAP_DANCE_PREFIX) {
      reply.set(req);
      this.emitReply(reply);
      return;
    }

    if (req[0] === ATK_COMMAND.getKeyboardValue && req[1] === ATK_CUSTOM_ID && req[2] === 0) {
      reply[1] = ATK_CUSTOM_ID;
      reply[5] = 0x02;
      reply[6] = 0x10; // Firmware 2.10
      this.emitReply(reply);
      return;
    }

    if ((req[0] === ATK_COMMAND.getKeyboardValue || req[0] === ATK_COMMAND.setKeyboardValue) && req[1] === ATK_CUSTOM_ID) {
      const ch = req[2]!;
      reply[1] = ATK_CUSTOM_ID;
      reply[2] = ch;
      const isSet = req[0] === ATK_COMMAND.setKeyboardValue;

      switch (ch) {
        case ATK_CHANNEL.travel:
          reply.set([
            ...u16Bytes(4000), ...u16Bytes(100), ...u16Bytes(10),
            ...u16Bytes(2000), ...u16Bytes(50), ...u16Bytes(10),
          ], 3);
          break;
        case ATK_CHANNEL.deadBand:
          if (isSet) this.deadZone = [(req[3]! << 8) | req[4]!, (req[5]! << 8) | req[6]!];
          reply.set([...u16Bytes(this.deadZone[0]!), ...u16Bytes(this.deadZone[1]!)], 3);
          break;
        case ATK_CHANNEL.feature:
          if (isSet) this.feature = [req[3]!, req[4]!, req[5]!, req[6]!, req[7]!, this.feature[5]!];
          reply.set(this.feature, 3);
          break;
        case ATK_CHANNEL.gameMode:
        case ATK_CHANNEL.aiMatch:
        case ATK_CHANNEL.bottomOptimize:
          if (isSet) this.flags.set(ch, req[3]!);
          reply[3] = this.flags.get(ch) ?? 0;
          break;
        case ATK_CHANNEL.reportRate:
          if (isSet) this.reportRateCode = req[3]!;
          reply[3] = this.reportRateCode;
          break;
        case ATK_CHANNEL.lightOff:
          if (isSet) this.sleepMinutes = req[3]!;
          reply[3] = this.sleepMinutes;
          break;
        case ATK_CHANNEL.oneTogTh: {
          const key = `${req[3]}:${req[4]}`;
          if (isSet) this.travel.set(key, (req[5]! << 8) | req[6]!);
          const val = this.travel.get(key) ?? 1200;
          reply[3] = req[3]!;
          reply[4] = req[4]!;
          reply.set(u16Bytes(val), 5);
          break;
        }
        case ATK_CHANNEL.oneRt: {
          const key = `${req[3]}:${req[4]}`;
          if (isSet) {
            this.rt.set(key, {
              enabled: req[5]!,
              release: (req[6]! << 8) | req[7]!,
              press: (req[8]! << 8) | req[9]!,
            });
          }
          const entry = this.rt.get(key) ?? { enabled: 0, release: 200, press: 200 };
          reply[3] = req[3]!;
          reply[4] = req[4]!;
          reply[5] = entry.enabled;
          reply.set(u16Bytes(entry.release), 6);
          reply.set(u16Bytes(entry.press), 8);
          break;
        }
        case ATK_CHANNEL.keyLight: {
          const key = req[3]!;
          if (isSet) this.keyLights.set(key, [req[4]!, req[5]!, req[6]!]);
          const color = this.keyLights.get(key) ?? [0, 210, 255];
          reply[3] = key;
          reply.set(color, 4);
          break;
        }
        case ATK_CHANNEL.decorationLight:
        case ATK_CHANNEL.logoLight:
        case ATK_CHANNEL.sideLight: {
          const zone = ch === ATK_CHANNEL.decorationLight ? (isSet ? req[10]! : req[3]!) : ch;
          if (isSet) this.zoneLights.set(zone, [...req.slice(3, 10)]);
          const dataBytes = this.zoneLights.get(zone) ?? [1, 1, 180, 128, 0, 210, 255];
          reply.set(dataBytes, 3);
          break;
        }
        case ATK_CHANNEL.advancedKey: {
          const index = req[6]!;
          if (isSet) {
            this.advanced.set(index, req.slice());
          }
          const stored = this.advanced.get(index);
          if (stored) reply.set(stored.subarray(3), 3);
          else { reply[5] = 1; reply[6] = index; reply[8] = index; }
          break;
        }
        default:
          reply.set(req);
          break;
      }
      this.emitReply(reply);
      return;
    }

    this.emitReply(reply);
  }
}

export const ATK_PREVIEW_LABEL = "MADLIONS MAD68 HE (preview data)";
export const ATK_PREVIEW_RATE_COUNT = ATK_REPORT_RATES.length;

export function atkPreviewClient(): AtkKeyboardClient {
  return new AtkKeyboardClient(new FakeAtkBoard(5) as unknown as HIDDevice);
}
