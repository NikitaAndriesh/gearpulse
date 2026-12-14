/*
 * Clean-room Protobuf v3 wire encoder/decoder for ZMK Studio RPC messages
 * (`zmk.studio`, `zmk.core`, `zmk.behaviors`, `zmk.keymap`, `zmk.meta`).
 *
 * Schema references:
 * - zmkfirmware/zmk-studio-messages (https://github.com/zmkfirmware/zmk-studio-messages, Apache-2.0)
 * - zmkfirmware/zmk-studio (https://github.com/zmkfirmware/zmk-studio, Apache-2.0)
 * - GearPulse host license: AGPL-3.0-or-later
 */

import { describeViaKeycode, type ViaKey } from "@openmouse/keyboard-protocol/via";

export type ZmkLockState = "locked" | "unlocked";

export type ZmkMetaError =
  | "GENERIC"
  | "UNLOCK_REQUIRED"
  | "RPC_NOT_FOUND"
  | "MSG_DECODE_FAILED"
  | "MSG_ENCODE_FAILED";

export type ZmkSetBindingError =
  | "OK"
  | "INVALID_LOCATION"
  | "INVALID_BEHAVIOR"
  | "INVALID_PARAMETERS";

export type ZmkSaveChangesError =
  | "OK"
  | "GENERIC"
  | "NOT_SUPPORTED"
  | "NO_SPACE";

export interface ZmkDeviceInfo {
  name: string;
  serialNumber: Uint8Array;
  serialNumberHex: string;
}

export interface ZmkBehaviorBinding {
  behaviorId: number;
  param1: number;
  param2: number;
}

export interface ZmkLayer {
  id: number;
  name: string;
  bindings: ZmkBehaviorBinding[];
}

export interface ZmkKeymap {
  layers: ZmkLayer[];
  availableLayers: number;
  maxLayerNameLength: number;
}

export interface ZmkKeyPhysicalAttrs {
  /** Width in centi-keyunits (100 = 1u). */
  width: number;
  /** Height in centi-keyunits (100 = 1u). */
  height: number;
  /** X position in centi-keyunits. */
  x: number;
  /** Y position in centi-keyunits. */
  y: number;
  /** Rotation angle in centi-degrees (e.g. -3000 = -30 deg). */
  r: number;
  /** Rotation origin X in centi-keyunits. */
  rx: number;
  /** Rotation origin Y in centi-keyunits. */
  ry: number;
}

export interface ZmkPhysicalLayout {
  name: string;
  keys: ZmkKeyPhysicalAttrs[];
}

export interface ZmkPhysicalLayouts {
  activeLayoutIndex: number;
  layouts: ZmkPhysicalLayout[];
}

export type ZmkBehaviorParamType =
  | { kind: "nil" }
  | { kind: "constant"; value: number }
  | { kind: "range"; min: number; max: number }
  | { kind: "hidUsage"; keyboardMax: number; consumerMax: number }
  | { kind: "layerId" };

export interface ZmkBehaviorParameterDesc {
  name: string;
  valueType: ZmkBehaviorParamType;
}

export interface ZmkBehaviorMetadataSet {
  param1: ZmkBehaviorParameterDesc[];
  param2: ZmkBehaviorParameterDesc[];
}

export interface ZmkBehaviorDetails {
  id: number;
  displayName: string;
  metadata: ZmkBehaviorMetadataSet[];
}

export type ZmkCoreRequest =
  | { kind: "getDeviceInfo" }
  | { kind: "getLockState" }
  | { kind: "lock" }
  | { kind: "resetSettings" };

export type ZmkBehaviorsRequest =
  | { kind: "listAllBehaviors" }
  | { kind: "getBehaviorDetails"; behaviorId: number };

export type ZmkKeymapRequest =
  | { kind: "getKeymap" }
  | { kind: "setLayerBinding"; layerId: number; keyPosition: number; binding: ZmkBehaviorBinding }
  | { kind: "checkUnsavedChanges" }
  | { kind: "saveChanges" }
  | { kind: "discardChanges" }
  | { kind: "getPhysicalLayouts" }
  | { kind: "setActivePhysicalLayout"; layoutIndex: number }
  | { kind: "moveLayer"; startIndex: number; destIndex: number }
  | { kind: "addLayer" }
  | { kind: "removeLayer"; layerIndex: number }
  | { kind: "restoreLayer"; layerId: number; atIndex: number }
  | { kind: "setLayerProps"; layerId: number; name: string };

export interface ZmkStudioRequest {
  requestId: number;
  subsystem:
    | { subsystem: "core"; core: ZmkCoreRequest }
    | { subsystem: "behaviors"; behaviors: ZmkBehaviorsRequest }
    | { subsystem: "keymap"; keymap: ZmkKeymapRequest };
}

export type ZmkStudioSubsystemResponse =
  | { subsystem: "meta"; meta: { kind: "noResponse" } | { kind: "simpleError"; error: ZmkMetaError; code: number } }
  | { subsystem: "core"; core: ZmkCoreResponse }
  | { subsystem: "behaviors"; behaviors: ZmkBehaviorsResponse }
  | { subsystem: "keymap"; keymap: ZmkKeymapResponse };

export type ZmkCoreResponse =
  | { kind: "getDeviceInfo"; info: ZmkDeviceInfo }
  | { kind: "getLockState"; state: ZmkLockState }
  | { kind: "resetSettings"; ok: boolean };

export type ZmkBehaviorsResponse =
  | { kind: "listAllBehaviors"; behaviors: number[] }
  | { kind: "getBehaviorDetails"; details: ZmkBehaviorDetails };

export type ZmkKeymapResponse =
  | { kind: "getKeymap"; keymap: ZmkKeymap }
  | { kind: "setLayerBinding"; status: ZmkSetBindingError; code: number }
  | { kind: "checkUnsavedChanges"; hasUnsavedChanges: boolean }
  | { kind: "saveChanges"; ok: true }
  | { kind: "saveChanges"; ok: false; error: ZmkSaveChangesError; code: number }
  | { kind: "discardChanges"; ok: boolean }
  | { kind: "getPhysicalLayouts"; layouts: ZmkPhysicalLayouts }
  | { kind: "setActivePhysicalLayout"; ok: true; keymap: ZmkKeymap }
  | { kind: "setActivePhysicalLayout"; ok: false; code: number }
  | { kind: "moveLayer"; ok: true; keymap: ZmkKeymap }
  | { kind: "moveLayer"; ok: false; code: number }
  | { kind: "addLayer"; ok: true; index: number; layer: ZmkLayer }
  | { kind: "addLayer"; ok: false; code: number }
  | { kind: "removeLayer"; ok: boolean; code: number }
  | { kind: "restoreLayer"; ok: true; layer: ZmkLayer }
  | { kind: "restoreLayer"; ok: false; code: number }
  | { kind: "setLayerProps"; code: number };

export type ZmkStudioNotification =
  | { subsystem: "core"; kind: "lockStateChanged"; state: ZmkLockState }
  | { subsystem: "keymap"; kind: "unsavedChangesStatusChanged"; hasUnsavedChanges: boolean };

export type ZmkStudioResponse =
  | {
      type: "requestResponse";
      requestId: number;
      payload: ZmkStudioSubsystemResponse;
    }
  | {
      type: "notification";
      notification: ZmkStudioNotification;
    };

// --- Proto3 low-level wire primitives ---

const WIRE_VARINT = 0;
const WIRE_FIXED64 = 1;
const WIRE_BYTES = 2;
const WIRE_FIXED32 = 5;

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder("utf-8", { fatal: false });

export function encodeZigZag32(n: number): number {
  return ((n << 1) ^ (n >> 31)) >>> 0;
}

export function decodeZigZag32(u: number): number {
  return (u >>> 1) ^ -(u & 1);
}

class ProtoWriter {
  private readonly bytes: number[] = [];

  writeVarint(value: number): void {
    let v = value >>> 0;
    while (v >= 0x80) {
      this.bytes.push((v & 0x7f) | 0x80);
      v >>>= 7;
    }
    this.bytes.push(v);
  }

  writeSignedVarint32(value: number): void {
    if (value >= 0) {
      this.writeVarint(value);
      return;
    }
    // Two's complement 64-bit varint for negative int32
    let big = BigInt.asUintN(64, BigInt(Math.trunc(value)));
    while (big >= 0x80n) {
      this.bytes.push(Number(big & 0x7fn) | 0x80);
      big >>= 7n;
    }
    this.bytes.push(Number(big));
  }

  writeTag(fieldNumber: number, wireType: number): void {
    this.writeVarint((fieldNumber << 3) | wireType);
  }

  writeUint32(fieldNumber: number, value: number, emitZero = false): void {
    if (!emitZero && (value >>> 0) === 0) return;
    this.writeTag(fieldNumber, WIRE_VARINT);
    this.writeVarint(value >>> 0);
  }

  writeSint32(fieldNumber: number, value: number, emitZero = false): void {
    if (!emitZero && value === 0) return;
    this.writeTag(fieldNumber, WIRE_VARINT);
    this.writeVarint(encodeZigZag32(value));
  }

  writeInt32(fieldNumber: number, value: number, emitZero = false): void {
    if (!emitZero && value === 0) return;
    this.writeTag(fieldNumber, WIRE_VARINT);
    this.writeSignedVarint32(value);
  }

  writeBool(fieldNumber: number, value: boolean, emitFalse = false): void {
    if (!emitFalse && !value) return;
    this.writeTag(fieldNumber, WIRE_VARINT);
    this.bytes.push(value ? 1 : 0);
  }

  writeBytes(fieldNumber: number, payload: Uint8Array, emitEmpty = false): void {
    if (!emitEmpty && payload.length === 0) return;
    this.writeTag(fieldNumber, WIRE_BYTES);
    this.writeVarint(payload.length);
    for (let i = 0; i < payload.length; i += 1) {
      this.bytes.push(payload[i]!);
    }
  }

  writeString(fieldNumber: number, value: string, emitEmpty = false): void {
    if (!emitEmpty && value.length === 0) return;
    this.writeBytes(fieldNumber, textEncoder.encode(value), emitEmpty);
  }

  writeMessage(fieldNumber: number, build: (nested: ProtoWriter) => void, emitEmpty = false): void {
    const nested = new ProtoWriter();
    build(nested);
    this.writeBytes(fieldNumber, nested.finish(), emitEmpty);
  }

  finish(): Uint8Array<ArrayBuffer> {
    const buf = new ArrayBuffer(this.bytes.length);
    const out = new Uint8Array(buf);
    out.set(this.bytes);
    return out;
  }
}

interface RawField {
  field: number;
  wireType: number;
  varint?: number;
  signedVarint?: number;
  bytes?: Uint8Array;
}

function readVarintAt(data: Uint8Array, start: number): { value: number; signed: number; next: number } {
  let result = 0n;
  let shift = 0n;
  let pos = start;
  while (pos < data.length) {
    const byte = BigInt(data[pos]!);
    pos += 1;
    result |= (byte & 0x7fn) << shift;
    if ((byte & 0x80n) === 0n) {
      const u32 = Number(BigInt.asUintN(32, result));
      const i32 = Number(BigInt.asIntN(32, result));
      return { value: u32, signed: i32, next: pos };
    }
    shift += 7n;
    if (shift > 64n) throw new Error("Protobuf varint overflow.");
  }
  throw new Error("Truncated protobuf varint.");
}

function readProtoFields(data: Uint8Array): RawField[] {
  const fields: RawField[] = [];
  let pos = 0;
  while (pos < data.length) {
    const tag = readVarintAt(data, pos);
    pos = tag.next;
    const field = tag.value >>> 3;
    const wireType = tag.value & 0x07;
    if (field === 0) throw new Error("Invalid protobuf field number 0.");

    if (wireType === WIRE_VARINT) {
      const val = readVarintAt(data, pos);
      pos = val.next;
      fields.push({ field, wireType, varint: val.value, signedVarint: val.signed });
    } else if (wireType === WIRE_FIXED64) {
      if (pos + 8 > data.length) throw new Error("Truncated fixed64 field.");
      fields.push({ field, wireType, bytes: data.subarray(pos, pos + 8) });
      pos += 8;
    } else if (wireType === WIRE_BYTES) {
      const len = readVarintAt(data, pos);
      pos = len.next;
      if (pos + len.value > data.length) throw new Error("Truncated length-delimited field.");
      fields.push({ field, wireType, bytes: data.subarray(pos, pos + len.value) });
      pos += len.value;
    } else if (wireType === WIRE_FIXED32) {
      if (pos + 4 > data.length) throw new Error("Truncated fixed32 field.");
      fields.push({ field, wireType, bytes: data.subarray(pos, pos + 4) });
      pos += 4;
    } else {
      throw new Error(`Unsupported protobuf wire type ${wireType}.`);
    }
  }
  return fields;
}

function readPackedUint32(bytes: Uint8Array): number[] {
  const out: number[] = [];
  let pos = 0;
  while (pos < bytes.length) {
    const val = readVarintAt(bytes, pos);
    out.push(val.value);
    pos = val.next;
  }
  return out;
}

// --- Request Encoding ---

function writeBehaviorBinding(w: ProtoWriter, binding: ZmkBehaviorBinding): void {
  w.writeSint32(1, binding.behaviorId, false);
  w.writeUint32(2, binding.param1, false);
  w.writeUint32(3, binding.param2, false);
}

function encodeCoreRequest(w: ProtoWriter, req: ZmkCoreRequest): void {
  if (req.kind === "getDeviceInfo") w.writeBool(1, true, true);
  else if (req.kind === "getLockState") w.writeBool(2, true, true);
  else if (req.kind === "lock") w.writeBool(3, true, true);
  else w.writeBool(4, true, true);
}

function encodeBehaviorsRequest(w: ProtoWriter, req: ZmkBehaviorsRequest): void {
  if (req.kind === "listAllBehaviors") {
    w.writeBool(1, true, true);
  } else {
    w.writeMessage(2, (sub) => sub.writeUint32(1, req.behaviorId, true), true);
  }
}

function encodeKeymapRequest(w: ProtoWriter, req: ZmkKeymapRequest): void {
  switch (req.kind) {
    case "getKeymap":
      w.writeBool(1, true, true);
      break;
    case "setLayerBinding":
      w.writeMessage(
        2,
        (sub) => {
          sub.writeUint32(1, req.layerId);
          sub.writeInt32(2, req.keyPosition);
          sub.writeMessage(3, (b) => writeBehaviorBinding(b, req.binding), true);
        },
        true,
      );
      break;
    case "checkUnsavedChanges":
      w.writeBool(3, true, true);
      break;
    case "saveChanges":
      w.writeBool(4, true, true);
      break;
    case "discardChanges":
      w.writeBool(5, true, true);
      break;
    case "getPhysicalLayouts":
      w.writeBool(6, true, true);
      break;
    case "setActivePhysicalLayout":
      w.writeUint32(7, req.layoutIndex, true);
      break;
    case "moveLayer":
      w.writeMessage(
        8,
        (sub) => {
          sub.writeUint32(1, req.startIndex);
          sub.writeUint32(2, req.destIndex);
        },
        true,
      );
      break;
    case "addLayer":
      w.writeMessage(9, () => undefined, true);
      break;
    case "removeLayer":
      w.writeMessage(10, (sub) => sub.writeUint32(1, req.layerIndex), true);
      break;
    case "restoreLayer":
      w.writeMessage(
        11,
        (sub) => {
          sub.writeUint32(1, req.layerId);
          sub.writeUint32(2, req.atIndex);
        },
        true,
      );
      break;
    case "setLayerProps":
      w.writeMessage(
        12,
        (sub) => {
          sub.writeUint32(1, req.layerId);
          sub.writeString(2, req.name);
        },
        true,
      );
      break;
  }
}

export function encodeZmkStudioRequest(request: ZmkStudioRequest): Uint8Array<ArrayBuffer> {
  const writer = new ProtoWriter();
  writer.writeUint32(1, request.requestId);
  if (request.subsystem.subsystem === "core") {
    const core = request.subsystem.core;
    writer.writeMessage(3, (sub) => encodeCoreRequest(sub, core), true);
  } else if (request.subsystem.subsystem === "behaviors") {
    const behaviors = request.subsystem.behaviors;
    writer.writeMessage(4, (sub) => encodeBehaviorsRequest(sub, behaviors), true);
  } else {
    const keymap = request.subsystem.keymap;
    writer.writeMessage(5, (sub) => encodeKeymapRequest(sub, keymap), true);
  }
  return writer.finish();
}

// --- Response Decoding ---

const META_ERRORS: readonly ZmkMetaError[] = [
  "GENERIC",
  "UNLOCK_REQUIRED",
  "RPC_NOT_FOUND",
  "MSG_DECODE_FAILED",
  "MSG_ENCODE_FAILED",
];

const SET_BINDING_ERRORS: readonly ZmkSetBindingError[] = [
  "OK",
  "INVALID_LOCATION",
  "INVALID_BEHAVIOR",
  "INVALID_PARAMETERS",
];

const SAVE_ERRORS: readonly ZmkSaveChangesError[] = ["OK", "GENERIC", "NOT_SUPPORTED", "NO_SPACE"];

function decodeLockState(value: number | undefined): ZmkLockState {
  return value === 1 ? "unlocked" : "locked";
}

function decodeBehaviorBinding(bytes: Uint8Array): ZmkBehaviorBinding {
  let behaviorId = 0;
  let param1 = 0;
  let param2 = 0;
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.varint !== undefined) behaviorId = decodeZigZag32(f.varint);
    else if (f.field === 2 && f.varint !== undefined) param1 = f.varint;
    else if (f.field === 3 && f.varint !== undefined) param2 = f.varint;
  }
  return { behaviorId, param1, param2 };
}

function decodeLayer(bytes: Uint8Array): ZmkLayer {
  let id = 0;
  let name = "";
  const bindings: ZmkBehaviorBinding[] = [];
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.varint !== undefined) id = f.varint;
    else if (f.field === 2 && f.bytes) name = textDecoder.decode(f.bytes);
    else if (f.field === 3 && f.bytes) bindings.push(decodeBehaviorBinding(f.bytes));
  }
  return { id, name, bindings };
}

function decodeKeymap(bytes: Uint8Array): ZmkKeymap {
  const layers: ZmkLayer[] = [];
  let availableLayers = 0;
  let maxLayerNameLength = 0;
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.bytes) layers.push(decodeLayer(f.bytes));
    else if (f.field === 2 && f.varint !== undefined) availableLayers = f.varint;
    else if (f.field === 3 && f.varint !== undefined) maxLayerNameLength = f.varint;
  }
  return { layers, availableLayers, maxLayerNameLength };
}

function decodeKeyPhysicalAttrs(bytes: Uint8Array): ZmkKeyPhysicalAttrs {
  let width = 0;
  let height = 0;
  let x = 0;
  let y = 0;
  let r = 0;
  let rx = 0;
  let ry = 0;
  for (const f of readProtoFields(bytes)) {
    if (f.varint === undefined) continue;
    const val = decodeZigZag32(f.varint);
    if (f.field === 1) width = val;
    else if (f.field === 2) height = val;
    else if (f.field === 3) x = val;
    else if (f.field === 4) y = val;
    else if (f.field === 5) r = val;
    else if (f.field === 6) rx = val;
    else if (f.field === 7) ry = val;
  }
  return { width, height, x, y, r, rx, ry };
}

function decodePhysicalLayout(bytes: Uint8Array): ZmkPhysicalLayout {
  let name = "";
  const keys: ZmkKeyPhysicalAttrs[] = [];
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.bytes) name = textDecoder.decode(f.bytes);
    else if (f.field === 2 && f.bytes) keys.push(decodeKeyPhysicalAttrs(f.bytes));
  }
  return { name, keys };
}

function decodePhysicalLayouts(bytes: Uint8Array): ZmkPhysicalLayouts {
  let activeLayoutIndex = 0;
  const layouts: ZmkPhysicalLayout[] = [];
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.varint !== undefined) activeLayoutIndex = f.varint;
    else if (f.field === 2 && f.bytes) layouts.push(decodePhysicalLayout(f.bytes));
  }
  return { activeLayoutIndex, layouts };
}

function decodeBehaviorParamDesc(bytes: Uint8Array): ZmkBehaviorParameterDesc {
  let name = "";
  let valueType: ZmkBehaviorParamType = { kind: "nil" };
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.bytes) {
      name = textDecoder.decode(f.bytes);
    } else if (f.field === 2) {
      valueType = { kind: "nil" };
    } else if (f.field === 3 && f.varint !== undefined) {
      valueType = { kind: "constant", value: f.varint };
    } else if (f.field === 4 && f.bytes) {
      let min = 0;
      let max = 0;
      for (const rf of readProtoFields(f.bytes)) {
        if (rf.field === 1 && rf.signedVarint !== undefined) min = rf.signedVarint;
        else if (rf.field === 2 && rf.signedVarint !== undefined) max = rf.signedVarint;
      }
      valueType = { kind: "range", min, max };
    } else if (f.field === 5 && f.bytes) {
      let keyboardMax = 0;
      let consumerMax = 0;
      for (const hf of readProtoFields(f.bytes)) {
        if (hf.field === 1 && hf.varint !== undefined) keyboardMax = hf.varint;
        else if (hf.field === 2 && hf.varint !== undefined) consumerMax = hf.varint;
      }
      valueType = { kind: "hidUsage", keyboardMax, consumerMax };
    } else if (f.field === 6) {
      valueType = { kind: "layerId" };
    }
  }
  return { name, valueType };
}

function decodeBehaviorDetails(bytes: Uint8Array): ZmkBehaviorDetails {
  let id = 0;
  let displayName = "";
  const metadata: ZmkBehaviorMetadataSet[] = [];
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.varint !== undefined) id = f.varint;
    else if (f.field === 2 && f.bytes) displayName = textDecoder.decode(f.bytes);
    else if (f.field === 3 && f.bytes) {
      const param1: ZmkBehaviorParameterDesc[] = [];
      const param2: ZmkBehaviorParameterDesc[] = [];
      for (const mf of readProtoFields(f.bytes)) {
        if (mf.field === 1 && mf.bytes) param1.push(decodeBehaviorParamDesc(mf.bytes));
        else if (mf.field === 2 && mf.bytes) param2.push(decodeBehaviorParamDesc(mf.bytes));
      }
      metadata.push({ param1, param2 });
    }
  }
  return { id, displayName, metadata };
}

function decodeMetaResponse(bytes: Uint8Array): ZmkStudioSubsystemResponse {
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1) return { subsystem: "meta", meta: { kind: "noResponse" } };
    if (f.field === 2 && f.varint !== undefined) {
      const error = META_ERRORS[f.varint] ?? "GENERIC";
      return { subsystem: "meta", meta: { kind: "simpleError", error, code: f.varint } };
    }
  }
  return { subsystem: "meta", meta: { kind: "simpleError", error: "GENERIC", code: 0 } };
}

function decodeCoreResponse(bytes: Uint8Array): ZmkCoreResponse {
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.bytes) {
      let name = "";
      let serialNumber: Uint8Array = new Uint8Array(0);
      for (const df of readProtoFields(f.bytes)) {
        if (df.field === 1 && df.bytes) name = textDecoder.decode(df.bytes);
        else if (df.field === 2 && df.bytes) serialNumber = df.bytes.slice();
      }
      const serialNumberHex = Array.from(serialNumber, (b) => b.toString(16).padStart(2, "0")).join("").toUpperCase();
      return { kind: "getDeviceInfo", info: { name, serialNumber, serialNumberHex } };
    }
    if (f.field === 2) {
      return { kind: "getLockState", state: decodeLockState(f.varint) };
    }
    if (f.field === 4) {
      return { kind: "resetSettings", ok: (f.varint ?? 0) !== 0 };
    }
  }
  throw new Error("Empty zmk.core.Response message.");
}

function decodeBehaviorsResponse(bytes: Uint8Array): ZmkBehaviorsResponse {
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.bytes) {
      const behaviors: number[] = [];
      for (const lf of readProtoFields(f.bytes)) {
        if (lf.field === 1 && lf.wireType === WIRE_BYTES && lf.bytes) {
          behaviors.push(...readPackedUint32(lf.bytes));
        } else if (lf.field === 1 && lf.varint !== undefined) {
          behaviors.push(lf.varint);
        }
      }
      return { kind: "listAllBehaviors", behaviors };
    }
    if (f.field === 2 && f.bytes) {
      return { kind: "getBehaviorDetails", details: decodeBehaviorDetails(f.bytes) };
    }
  }
  throw new Error("Empty zmk.behaviors.Response message.");
}

function decodeKeymapResultWithKeymap(bytes: Uint8Array): { ok: true; keymap: ZmkKeymap } | { ok: false; code: number } {
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.bytes) return { ok: true, keymap: decodeKeymap(f.bytes) };
    if (f.field === 2 && f.varint !== undefined) return { ok: false, code: f.varint };
  }
  return { ok: false, code: 1 };
}

function decodeKeymapResponse(bytes: Uint8Array): ZmkKeymapResponse {
  for (const f of readProtoFields(bytes)) {
    if (f.field === 1 && f.bytes) return { kind: "getKeymap", keymap: decodeKeymap(f.bytes) };
    if (f.field === 2 && f.varint !== undefined) {
      return { kind: "setLayerBinding", status: SET_BINDING_ERRORS[f.varint] ?? "INVALID_LOCATION", code: f.varint };
    }
    if (f.field === 3) return { kind: "checkUnsavedChanges", hasUnsavedChanges: (f.varint ?? 0) !== 0 };
    if (f.field === 4 && f.bytes) {
      for (const sf of readProtoFields(f.bytes)) {
        if (sf.field === 1) return { kind: "saveChanges", ok: true };
        if (sf.field === 2 && sf.varint !== undefined) {
          return { kind: "saveChanges", ok: false, error: SAVE_ERRORS[sf.varint] ?? "GENERIC", code: sf.varint };
        }
      }
      return { kind: "saveChanges", ok: true };
    }
    if (f.field === 5) return { kind: "discardChanges", ok: (f.varint ?? 0) !== 0 };
    if (f.field === 6 && f.bytes) return { kind: "getPhysicalLayouts", layouts: decodePhysicalLayouts(f.bytes) };
    if (f.field === 7 && f.bytes) {
      const res = decodeKeymapResultWithKeymap(f.bytes);
      return res.ok ? { kind: "setActivePhysicalLayout", ok: true, keymap: res.keymap } : { kind: "setActivePhysicalLayout", ok: false, code: res.code };
    }
    if (f.field === 8 && f.bytes) {
      const res = decodeKeymapResultWithKeymap(f.bytes);
      return res.ok ? { kind: "moveLayer", ok: true, keymap: res.keymap } : { kind: "moveLayer", ok: false, code: res.code };
    }
    if (f.field === 9 && f.bytes) {
      for (const af of readProtoFields(f.bytes)) {
        if (af.field === 1 && af.bytes) {
          let index = 0;
          let layer: ZmkLayer = { id: 0, name: "", bindings: [] };
          for (const df of readProtoFields(af.bytes)) {
            if (df.field === 1 && df.varint !== undefined) index = df.varint;
            else if (df.field === 2 && df.bytes) layer = decodeLayer(df.bytes);
          }
          return { kind: "addLayer", ok: true, index, layer };
        }
        if (af.field === 2 && af.varint !== undefined) return { kind: "addLayer", ok: false, code: af.varint };
      }
      return { kind: "addLayer", ok: false, code: 1 };
    }
    if (f.field === 10 && f.bytes) {
      for (const rf of readProtoFields(f.bytes)) {
        if (rf.field === 1) return { kind: "removeLayer", ok: true, code: 0 };
        if (rf.field === 2 && rf.varint !== undefined) return { kind: "removeLayer", ok: false, code: rf.varint };
      }
      return { kind: "removeLayer", ok: true, code: 0 };
    }
    if (f.field === 11 && f.bytes) {
      for (const rf of readProtoFields(f.bytes)) {
        if (rf.field === 1 && rf.bytes) return { kind: "restoreLayer", ok: true, layer: decodeLayer(rf.bytes) };
        if (rf.field === 2 && rf.varint !== undefined) return { kind: "restoreLayer", ok: false, code: rf.varint };
      }
      return { kind: "restoreLayer", ok: false, code: 1 };
    }
    if (f.field === 12 && f.varint !== undefined) {
      return { kind: "setLayerProps", code: f.varint };
    }
  }
  throw new Error("Empty zmk.keymap.Response message.");
}

export function decodeZmkStudioResponse(data: Uint8Array): ZmkStudioResponse {
  for (const f of readProtoFields(data)) {
    if (f.field === 1 && f.bytes) {
      let requestId = 0;
      let payload: ZmkStudioSubsystemResponse | null = null;
      for (const rf of readProtoFields(f.bytes)) {
        if (rf.field === 1 && rf.varint !== undefined) requestId = rf.varint;
        else if (rf.field === 2 && rf.bytes) payload = decodeMetaResponse(rf.bytes);
        else if (rf.field === 3 && rf.bytes) payload = { subsystem: "core", core: decodeCoreResponse(rf.bytes) };
        else if (rf.field === 4 && rf.bytes) payload = { subsystem: "behaviors", behaviors: decodeBehaviorsResponse(rf.bytes) };
        else if (rf.field === 5 && rf.bytes) payload = { subsystem: "keymap", keymap: decodeKeymapResponse(rf.bytes) };
      }
      if (!payload) throw new Error("ZMK Studio RequestResponse missing subsystem payload.");
      return { type: "requestResponse", requestId, payload };
    }
    if (f.field === 2 && f.bytes) {
      for (const nf of readProtoFields(f.bytes)) {
        if (nf.field === 2 && nf.bytes) {
          for (const cf of readProtoFields(nf.bytes)) {
            if (cf.field === 1) {
              return { type: "notification", notification: { subsystem: "core", kind: "lockStateChanged", state: decodeLockState(cf.varint) } };
            }
          }
        }
        if (nf.field === 5 && nf.bytes) {
          for (const kf of readProtoFields(nf.bytes)) {
            if (kf.field === 1) {
              return {
                type: "notification",
                notification: { subsystem: "keymap", kind: "unsavedChangesStatusChanged", hasUnsavedChanges: (kf.varint ?? 0) !== 0 },
              };
            }
          }
        }
      }
    }
  }
  throw new Error("Unknown ZMK Studio Response payload.");
}

// --- Layout & Keycode Helpers ---

/** Converts ZMK `PhysicalLayout` centi-unit keys into VIA-compatible `ViaKey` geometry for shared deck rendering. */
export function zmkPhysicalLayoutToViaKeys(layout: ZmkPhysicalLayout): {
  width: number;
  height: number;
  keys: ViaKey[];
} {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;

  const raw = layout.keys.map((k, idx) => {
    const x = k.x / 100;
    const y = k.y / 100;
    const w = k.width / 100;
    const h = k.height / 100;
    const r = k.r / 100;
    const rx = k.rx / 100;
    const ry = k.ry / 100;
    minX = Math.min(minX, x);
    minY = Math.min(minY, y);
    maxX = Math.max(maxX, x + w);
    maxY = Math.max(maxY, y + h);
    return { row: 0, col: idx, x, y, w, h, r, rx, ry };
  });

  if (raw.length === 0) return { width: 1, height: 1, keys: [] };

  const keys: ViaKey[] = raw.map((k) => ({
    ...k,
    x: k.x - minX,
    y: k.y - minY,
    rx: k.rx - minX,
    ry: k.ry - minY,
  }));

  return {
    width: Math.max(1, maxX - minX),
    height: Math.max(1, maxY - minY),
    keys,
  };
}

const ZMK_CONSUMER_LABELS: Readonly<Record<number, string>> = {
  0x00b5: "Next",
  0x00b6: "Prev",
  0x00b7: "Stop",
  0x00cd: "Play",
  0x00e2: "Mute",
  0x00e9: "Vol+",
  0x00ea: "Vol-",
  0x006f: "Bri+",
  0x0070: "Bri-",
};

const ZMK_MOD_NAMES: readonly [number, string][] = [
  [1 << 0, "LCtrl"],
  [1 << 1, "LShift"],
  [1 << 2, "LAlt"],
  [1 << 3, "LGui"],
  [1 << 4, "RCtrl"],
  [1 << 5, "RShift"],
  [1 << 6, "RAlt"],
  [1 << 7, "RGui"],
];

export function zmkHidUsageFromPageAndId(page: number, id: number): number {
  return (((page & 0xffff) << 16) | (id & 0xffff)) >>> 0;
}

export function zmkHidUsageToPageAndId(usage: number): { mods: number; page: number; id: number } {
  return {
    mods: (usage >>> 24) & 0xff,
    page: (usage >>> 16) & 0xff,
    id: usage & 0xffff,
  };
}

export function zmkHidUsageToLabel(usage: number): { label: string; title: string } {
  const { mods, page, id } = zmkHidUsageToPageAndId(usage);
  let base: { label: string; title: string };
  if (page === 0x07 && id <= 0xff) {
    base = describeViaKeycode(id, 12);
  } else if (page === 0x0c) {
    const known = ZMK_CONSUMER_LABELS[id];
    base = known
      ? { label: known, title: `Consumer ${known} (0x0C:${id.toString(16).toUpperCase()})` }
      : { label: `C:${id.toString(16).toUpperCase()}`, title: `Consumer Usage 0x${id.toString(16).toUpperCase()}` };
  } else {
    base = {
      label: `0x${usage.toString(16).toUpperCase()}`,
      title: `HID Usage 0x${usage.toString(16).toUpperCase()}`,
    };
  }
  if (mods === 0) return base;
  const modText = ZMK_MOD_NAMES.filter(([bit]) => (mods & bit) !== 0)
    .map(([, name]) => name)
    .join("+");
  return {
    label: `${modText}+${base.label}`,
    title: `${modText} + ${base.title}`,
  };
}

export function describeZmkBinding(
  binding: ZmkBehaviorBinding,
  behaviors: ReadonlyMap<number, ZmkBehaviorDetails>,
): { label: string; title: string } {
  const behavior = behaviors.get(binding.behaviorId);
  const name = behavior?.displayName ?? `Behavior ${binding.behaviorId}`;
  const lower = name.toLowerCase();

  if (lower.includes("transparent")) return { label: "▽", title: `${name} (Transparent)` };
  if (lower.includes("none")) return { label: "—", title: `${name} (None)` };

  const meta = behavior?.metadata?.[0];
  const p1Desc = meta?.param1?.[0]?.valueType;
  const p2Desc = meta?.param2?.[0]?.valueType;

  if (p1Desc?.kind === "hidUsage" && p2Desc?.kind === "hidUsage") {
    const hold = zmkHidUsageToLabel(binding.param1);
    const tap = zmkHidUsageToLabel(binding.param2);
    return { label: `${hold.label}/${tap.label}`, title: `${name}: Hold ${hold.title}, Tap ${tap.title}` };
  }
  if (p1Desc?.kind === "hidUsage" || lower === "key press" || lower === "&kp") {
    const usage = zmkHidUsageToLabel(binding.param1);
    return { label: usage.label, title: `${name}: ${usage.title}` };
  }
  if (p1Desc?.kind === "layerId" && p2Desc?.kind === "hidUsage") {
    const usage = zmkHidUsageToLabel(binding.param2);
    return { label: `L${binding.param1}/${usage.label}`, title: `${name}: Layer ${binding.param1}, ${usage.title}` };
  }
  if (p1Desc?.kind === "layerId" || lower.includes("layer") || lower.includes("momentary")) {
    return { label: `L${binding.param1}`, title: `${name}: Layer ${binding.param1}` };
  }
  if (binding.param1 === 0 && binding.param2 === 0) {
    return { label: name.slice(0, 8), title: name };
  }
  return {
    label: `${name.slice(0, 5)}(${binding.param1})`,
    title: `${name} (${binding.param1}, ${binding.param2})`,
  };
}
