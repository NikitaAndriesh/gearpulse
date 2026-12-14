/*
 * ZMK Studio framing codec (SOF 0xAB / ESC 0xAC / EOF 0xAD) and transport adapters.
 *
 * Transport status in GearPulse:
 * - Tauri Rust native serial (`src-tauri/`) is NOT yet implemented in this repository.
 * - WebSerial (`navigator.serial`) and WebBluetooth (`navigator.bluetooth`) adapters are
 *   provided when exposed by the WebView / Chromium runtime, alongside an abstract
 *   `ZmkTransport` interface for future native Tauri serial commands.
 *
 * Protocol references:
 * - zmkfirmware/zmk (https://github.com/zmkfirmware/zmk, MIT)
 * - zmkfirmware/zmk-studio (https://github.com/zmkfirmware/zmk-studio, Apache-2.0)
 * - GearPulse host license: AGPL-3.0-or-later
 */

export const ZMK_FRAME_SOF = 0xab;
export const ZMK_FRAME_ESC = 0xac;
export const ZMK_FRAME_EOF = 0xad;

export const ZMK_BLE_SERVICE_UUID = "00000000-0196-6107-c967-c5cfb1c2482a";
export const ZMK_BLE_CHAR_UUID = "00000001-0196-6107-c967-c5cfb1c2482a";

export const ZMK_USB_SERIAL_FILTERS = [
  { usbVendorId: 0x1d50 }, // OpenMoko / ZMK community default VID
  { usbVendorId: 0x1915 }, // Nordic Semiconductor
] as const;

export interface ZmkTransport {
  readonly kind: "webserial" | "webbluetooth" | "tauri-serial" | "mock";
  readonly label: string;
  open(): Promise<void>;
  close(): Promise<void>;
  send(payload: Uint8Array): Promise<void>;
  onFrame(listener: (payload: Uint8Array) => void): () => void;
  onDisconnect(listener: () => void): () => void;
}

export interface ZmkTransportCapabilities {
  webSerial: boolean;
  webBluetooth: boolean;
  tauriSerial: false;
}

export function detectZmkTransports(): ZmkTransportCapabilities {
  const nav = typeof navigator !== "undefined" ? (navigator as unknown as Record<string, unknown>) : null;
  return {
    webSerial: Boolean(nav && "serial" in nav && nav.serial),
    webBluetooth: Boolean(nav && "bluetooth" in nav && nav.bluetooth),
    tauriSerial: false,
  };
}

/** Wraps a protobuf payload in ZMK Studio SOF/ESC/EOF framing. */
export function encodeZmkFrame(payload: Uint8Array): Uint8Array<ArrayBuffer> {
  const bytes: number[] = [ZMK_FRAME_SOF];
  for (let i = 0; i < payload.length; i += 1) {
    const b = payload[i]!;
    if (b === ZMK_FRAME_SOF || b === ZMK_FRAME_ESC || b === ZMK_FRAME_EOF) {
      bytes.push(ZMK_FRAME_ESC);
    }
    bytes.push(b);
  }
  bytes.push(ZMK_FRAME_EOF);
  const out = new Uint8Array(new ArrayBuffer(bytes.length));
  out.set(bytes);
  return out;
}

/** Streaming decoder for byte-stuffed ZMK Studio frames across serial or GATT chunks. */
export class ZmkFrameDecoder {
  private inFrame = false;
  private escaped = false;
  private buffer: number[] = [];

  push(chunk: Uint8Array): Uint8Array[] {
    const frames: Uint8Array[] = [];
    for (let i = 0; i < chunk.length; i += 1) {
      const b = chunk[i]!;
      if (this.escaped) {
        if (this.inFrame) {
          this.buffer.push(b);
        }
        this.escaped = false;
        continue;
      }
      if (b === ZMK_FRAME_ESC) {
        this.escaped = true;
        continue;
      }
      if (b === ZMK_FRAME_SOF) {
        this.inFrame = true;
        this.buffer = [];
        continue;
      }
      if (b === ZMK_FRAME_EOF) {
        if (this.inFrame) {
          frames.push(new Uint8Array(this.buffer));
          this.inFrame = false;
          this.buffer = [];
        }
        continue;
      }
      if (this.inFrame) {
        this.buffer.push(b);
      }
    }
    return frames;
  }

  reset(): void {
    this.inFrame = false;
    this.escaped = false;
    this.buffer = [];
  }
}

// --- Minimal structural types for WebSerial / WebBluetooth without global DOM typings ---

interface WebSerialPortLike {
  readonly readable: ReadableStream<Uint8Array> | null;
  readonly writable: WritableStream<Uint8Array> | null;
  open(options: { baudRate: number }): Promise<void>;
  close(): Promise<void>;
  getInfo?(): { usbVendorId?: number; usbProductId?: number };
  addEventListener?(type: string, listener: () => void): void;
  removeEventListener?(type: string, listener: () => void): void;
}

interface WebSerialLike {
  requestPort(options?: { filters?: readonly { usbVendorId?: number; usbProductId?: number }[] }): Promise<WebSerialPortLike>;
}

interface GattCharacteristicLike {
  startNotifications(): Promise<GattCharacteristicLike>;
  stopNotifications?(): Promise<GattCharacteristicLike>;
  writeValueWithResponse?(value: BufferSource): Promise<void>;
  writeValue?(value: BufferSource): Promise<void>;
  addEventListener(type: string, listener: (event: Event & { target: { value?: DataView } }) => void): void;
  removeEventListener(type: string, listener: (event: Event & { target: { value?: DataView } }) => void): void;
}

interface WebBluetoothDeviceLike {
  readonly name?: string;
  readonly gatt?: {
    readonly connected: boolean;
    connect(): Promise<{
      getPrimaryService(uuid: string): Promise<{
        getCharacteristic(uuid: string): Promise<GattCharacteristicLike>;
      }>;
    }>;
    disconnect(): void;
  };
  addEventListener(type: string, listener: () => void): void;
  removeEventListener(type: string, listener: () => void): void;
}

interface WebBluetoothLike {
  requestDevice(options: { filters?: readonly { services?: string[] }[]; optionalServices?: string[] }): Promise<WebBluetoothDeviceLike>;
}

export class WebSerialZmkTransport implements ZmkTransport {
  readonly kind = "webserial" as const;
  readonly label: string;
  private readonly port: WebSerialPortLike;
  private readonly decoder = new ZmkFrameDecoder();
  private readonly frameListeners = new Set<(payload: Uint8Array) => void>();
  private readonly disconnectListeners = new Set<() => void>();
  private reader: ReadableStreamDefaultReader<Uint8Array> | null = null;
  private writer: WritableStreamDefaultWriter<Uint8Array> | null = null;
  private opened = false;
  private closing = false;

  constructor(port: WebSerialPortLike, label?: string) {
    this.port = port;
    const info = port.getInfo?.();
    if (label) {
      this.label = label;
    } else if (info?.usbVendorId !== undefined && info?.usbProductId !== undefined) {
      const vid = info.usbVendorId.toString(16).padStart(4, "0").toUpperCase();
      const pid = info.usbProductId.toString(16).padStart(4, "0").toUpperCase();
      this.label = `ZMK Serial (${vid}:${pid})`;
    } else {
      this.label = "ZMK Serial";
    }
  }

  static async requestPort(): Promise<WebSerialZmkTransport> {
    const serial = (navigator as unknown as { serial?: WebSerialLike }).serial;
    if (!serial) {
      throw new Error("WebSerial is not available in this runtime.");
    }
    const port = await serial.requestPort();
    return new WebSerialZmkTransport(port);
  }

  async open(): Promise<void> {
    if (this.opened) return;
    this.closing = false;
    this.decoder.reset();
    await this.port.open({ baudRate: 115200 });
    this.opened = true;
    this.port.addEventListener?.("disconnect", this.handleDisconnect);
    if (this.port.writable) {
      this.writer = this.port.writable.getWriter();
    }
    if (this.port.readable) {
      this.reader = this.port.readable.getReader();
      void this.readLoop();
    }
  }

  private async readLoop(): Promise<void> {
    const reader = this.reader;
    if (!reader) return;
    try {
      while (!this.closing) {
        const { value, done } = await reader.read();
        if (done) break;
        if (value) {
          for (const frame of this.decoder.push(value)) {
            for (const listener of this.frameListeners) listener(frame);
          }
        }
      }
    } catch {
      if (!this.closing) this.handleDisconnect();
    }
  }

  private readonly handleDisconnect = (): void => {
    this.opened = false;
    for (const listener of this.disconnectListeners) listener();
  };

  async send(payload: Uint8Array): Promise<void> {
    if (!this.opened || !this.writer) {
      throw new Error("ZMK serial transport is not open.");
    }
    await this.writer.write(encodeZmkFrame(payload));
  }

  onFrame(listener: (payload: Uint8Array) => void): () => void {
    this.frameListeners.add(listener);
    return () => this.frameListeners.delete(listener);
  }

  onDisconnect(listener: () => void): () => void {
    this.disconnectListeners.add(listener);
    return () => this.disconnectListeners.delete(listener);
  }

  async close(): Promise<void> {
    this.closing = true;
    this.port.removeEventListener?.("disconnect", this.handleDisconnect);
    try {
      await this.reader?.cancel();
    } catch {
      // ignore reader cancel failures on close
    }
    this.reader?.releaseLock();
    this.reader = null;
    try {
      await this.writer?.close();
    } catch {
      // ignore writer close failures
    }
    this.writer?.releaseLock();
    this.writer = null;
    if (this.opened) {
      this.opened = false;
      await this.port.close().catch(() => undefined);
    }
  }
}

export class WebBluetoothZmkTransport implements ZmkTransport {
  readonly kind = "webbluetooth" as const;
  readonly label: string;
  private readonly device: WebBluetoothDeviceLike;
  private readonly decoder = new ZmkFrameDecoder();
  private readonly frameListeners = new Set<(payload: Uint8Array) => void>();
  private readonly disconnectListeners = new Set<() => void>();
  private characteristic: GattCharacteristicLike | null = null;

  constructor(device: WebBluetoothDeviceLike) {
    this.device = device;
    this.label = device.name || "ZMK Bluetooth";
  }

  static async requestDevice(): Promise<WebBluetoothZmkTransport> {
    const bt = (navigator as unknown as { bluetooth?: WebBluetoothLike }).bluetooth;
    if (!bt) {
      throw new Error("WebBluetooth is not available in this runtime.");
    }
    const device = await bt.requestDevice({
      filters: [{ services: [ZMK_BLE_SERVICE_UUID] }],
      optionalServices: [ZMK_BLE_SERVICE_UUID],
    });
    return new WebBluetoothZmkTransport(device);
  }

  async open(): Promise<void> {
    if (!this.device.gatt) throw new Error("Bluetooth GATT is unavailable on this device.");
    this.decoder.reset();
    this.device.addEventListener("gattserverdisconnected", this.handleDisconnect);
    const server = await this.device.gatt.connect();
    const service = await server.getPrimaryService(ZMK_BLE_SERVICE_UUID);
    const char = await service.getCharacteristic(ZMK_BLE_CHAR_UUID);
    this.characteristic = char;
    char.addEventListener("characteristicvaluechanged", this.handleValueChanged);
    await char.startNotifications();
  }

  private readonly handleValueChanged = (event: Event & { target: { value?: DataView } }): void => {
    const view = event.target.value;
    if (!view) return;
    const chunk = new Uint8Array(view.buffer, view.byteOffset, view.byteLength);
    for (const frame of this.decoder.push(chunk)) {
      for (const listener of this.frameListeners) listener(frame);
    }
  };

  private readonly handleDisconnect = (): void => {
    for (const listener of this.disconnectListeners) listener();
  };

  async send(payload: Uint8Array): Promise<void> {
    if (!this.characteristic) throw new Error("ZMK Bluetooth characteristic is not connected.");
    const framed = encodeZmkFrame(payload);
    // Chunk writes to safe 20-byte BLE ATT MTU payloads when needed.
    const chunkSize = 20;
    for (let offset = 0; offset < framed.length; offset += chunkSize) {
      const slice = new Uint8Array(framed.slice(offset, offset + chunkSize));
      if (this.characteristic.writeValueWithResponse) {
        await this.characteristic.writeValueWithResponse(slice);
      } else if (this.characteristic.writeValue) {
        await this.characteristic.writeValue(slice);
      } else {
        throw new Error("Bluetooth characteristic is not writable.");
      }
    }
  }

  onFrame(listener: (payload: Uint8Array) => void): () => void {
    this.frameListeners.add(listener);
    return () => this.frameListeners.delete(listener);
  }

  onDisconnect(listener: () => void): () => void {
    this.disconnectListeners.add(listener);
    return () => this.disconnectListeners.delete(listener);
  }

  async close(): Promise<void> {
    this.device.removeEventListener("gattserverdisconnected", this.handleDisconnect);
    if (this.characteristic) {
      this.characteristic.removeEventListener("characteristicvaluechanged", this.handleValueChanged);
      await this.characteristic.stopNotifications?.().catch(() => undefined);
      this.characteristic = null;
    }
    this.device.gatt?.disconnect();
  }
}
