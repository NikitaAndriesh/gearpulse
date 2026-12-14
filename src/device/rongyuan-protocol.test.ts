import assert from "node:assert/strict";
import test from "node:test";
import {
  RONGYUAN_FEATURE_REPORT_SIZE,
  isRongyuanCandidatePid,
  lookupRongyuanDeviceById,
  lookupRongyuanPid,
} from "./rongyuan-devices.ts";
import {
  RONGYUAN_COMMAND,
  RONGYUAN_KEYMAP_SLOT_COUNT,
  RONGYUAN_KEYMAP_WRITE_CHUNK_COUNT,
  RONGYUAN_MAG_KEY_MODE,
  RONGYUAN_MAG_SLOT_COUNT,
  RONGYUAN_MAG_SUBOP,
  RONGYUAN_USERPIC_LED_SLOTS,
  buildFactoryReset,
  buildFnReadPage,
  buildGetDebounce,
  buildGetFeatureList,
  buildGetInfo,
  buildGetKbOption,
  buildGetKeyMagMode,
  buildGetLedOnOff,
  buildGetLedParams,
  buildGetMagCalibration,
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
  buildSetMagCalibration,
  buildSetPollingRate,
  buildSetProfile,
  buildSetSleepTime,
  buildUserPicReadPage,
  buildUserPicWriteChunks,
  buildUserPicWriteSingle,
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
  rongyuanChecksumBit7,
  rongyuanChecksumBit8,
  rongyuanVerifyChecksumBit7,
  rongyuanVerifyChecksumBit8,
} from "./rongyuan-protocol.ts";

test("checksums match ry5088-flasher Bit7 and monsgeek-rgb Bit8 vectors", () => {
  const infor = buildGetInfo();
  assert.equal(infor.length, RONGYUAN_FEATURE_REPORT_SIZE);
  assert.equal(infor[0], 0x8f);
  assert.equal(infor[7], 0x70);
  assert.equal(rongyuanVerifyChecksumBit7(infor), true);

  const customMode = buildSetCustomPictureMode();
  assert.deepEqual(
    Array.from(customMode.subarray(0, 9)),
    [0x07, 0x0d, 0x04, 0x04, 0x00, 0x00, 0xc8, 0xc8, 0x53],
  );
  assert.equal(rongyuanVerifyChecksumBit8(customMode), true);

  const tampered = customMode.slice();
  tampered[8] ^= 0x01;
  assert.equal(rongyuanVerifyChecksumBit8(tampered), false);

  const f7 = new Uint8Array(64);
  f7[0] = 0x10;
  f7[1] = 0x20;
  rongyuanChecksumBit7(f7);
  assert.equal(rongyuanVerifyChecksumBit7(f7), true);

  const f8 = new Uint8Array(64);
  f8[0] = 0x07;
  f8[5] = 0xff;
  rongyuanChecksumBit8(f8);
  assert.equal(rongyuanVerifyChecksumBit8(f8), true);
});

test("identity, revision, feature list, and factory reset encoders/decoders", () => {
  assert.deepEqual(
    decodeGetInfo(new Uint8Array([0x8f, 0x03, 0x09, 0, 0, 0, 0, 0x06, 0x03])),
    { devId: 2307, versionMajor: 3, versionMinor: 6, versionString: "v306", rawVersionBytes: [6, 3] },
  );
  assert.deepEqual(
    decodeGetInfo(new Uint8Array([0x8f, 0x53, 0x09, 0, 0, 0, 0, 0x02, 0x03])),
    { devId: 2387, versionMajor: 3, versionMinor: 2, versionString: "v302", rawVersionBytes: [2, 3] },
  );

  const revReq = buildGetRevision();
  assert.equal(revReq[0], RONGYUAN_COMMAND.getRev);
  assert.equal(rongyuanVerifyChecksumBit7(revReq), true);
  assert.deepEqual(decodeRevision(new Uint8Array([0x80, 0x06, 0x03, 0, 0, 0, 0, 0])), {
    major: 6,
    minor: 3,
    raw: 0x0603,
  });

  const featReq = buildGetFeatureList();
  assert.equal(featReq[0], RONGYUAN_COMMAND.getFeatureList);
  assert.equal(rongyuanVerifyChecksumBit7(featReq), true);
  assert.deepEqual(decodeFeatureList(new Uint8Array([0xe6, 1, 1, 1, 1, 0, 0, 0])), [1, 1, 1, 1]);

  const reset = buildFactoryReset();
  assert.deepEqual(Array.from(reset.subarray(0, 8)), [0x01, 0, 0, 0, 0, 0, 0, 0xfe]);
});

test("profile, polling rate, debounce, kb options, and sleep timer encoders/decoders", () => {
  const getProf = buildGetProfile();
  assert.equal(getProf[0], 0x84);
  assert.equal(rongyuanVerifyChecksumBit7(getProf), true);
  const setProf = buildSetProfile(2);
  assert.deepEqual(Array.from(setProf.subarray(0, 8)), [0x04, 2, 0, 0, 0, 0, 0, 0xf9]);
  assert.equal(decodeProfile(new Uint8Array([0x84, 2, 0, 0, 0, 0, 0, 0x79])), 2);

  const getPoll = buildGetPollingRate();
  assert.equal(getPoll[0], 0x83);
  const setPoll8k = buildSetPollingRate(8000);
  assert.deepEqual(Array.from(setPoll8k.subarray(0, 8)), [0x03, 0x00, 0x00, 0, 0, 0, 0, 0xfc]);
  const setPoll1k = buildSetPollingRate(1000);
  assert.deepEqual(Array.from(setPoll1k.subarray(0, 8)), [0x03, 0x00, 0x03, 0, 0, 0, 0, 0xf9]);
  assert.deepEqual(decodePollingRate(new Uint8Array([0x83, 0, 3, 0, 0, 0, 0, 0])), { code: 3, hz: 1000 });

  const getDeb = buildGetDebounce();
  assert.equal(getDeb[0], 0x86);
  const setDeb = buildSetDebounce(8);
  assert.deepEqual(Array.from(setDeb.subarray(0, 8)), [0x06, 8, 0, 0, 0, 0, 0, 0xf1]);
  assert.equal(decodeDebounce(new Uint8Array([0x86, 8, 0, 0, 0, 0, 0, 0])), 8);

  const getOpt = buildGetKbOption();
  assert.equal(getOpt[0], 0x89);
  const setOpt = buildSetKbOption({ osMode: 1, winLock: true, extra0: 3, extra1: 4 });
  assert.deepEqual(Array.from(setOpt.subarray(0, 8)), [0x09, 1, 1, 3, 4, 0, 0, 0xed]);
  assert.deepEqual(decodeKbOption(new Uint8Array([0x89, 1, 1, 3, 4, 0, 0, 0])), {
    osMode: 1,
    winLock: true,
    extra0: 3,
    extra1: 4,
  });

  // Sleep timers match ry5088-flasher/vendor_proto.c offsets verbatim
  const getSleep = buildGetSleepTime();
  assert.equal(getSleep[0], 0x91);
  const timers = {
    idleSec: 5,
    wirelessSleepSec: 60,
    deepWirelessSleepSec: 900,
    bluetoothSleepSec: 300,
    deepBluetoothSleepSec: 3600,
  };
  const setSleep = buildSetSleepTime(timers);
  assert.equal(setSleep[0], 0x11);
  assert.equal(rongyuanVerifyChecksumBit7(setSleep), true);
  assert.deepEqual(
    Array.from(setSleep.subarray(0, 16)),
    [0x11, 5, 0, 0, 0, 0, 0, 0xe9, 0x3c, 0x00, 0x84, 0x03, 0x2c, 0x01, 0x10, 0x0e],
  );
  const sleepReply = new Uint8Array([0x91, 5, 0, 0, 0, 0, 0, 0x3c, 0x00, 0x84, 0x03, 0x2c, 0x01, 0x10, 0x0e]);
  assert.deepEqual(decodeSleepTime(sleepReply), timers);
});

test("lighting encoders match monsgeek-rgb and ry5088-flasher Bit8 packets", () => {
  const getPower = buildGetLedOnOff();
  assert.equal(getPower[0], 0x85);
  const setPower = buildSetLedOnOff({ mainOn: true, sideOn: false });
  assert.deepEqual(Array.from(setPower.subarray(0, 8)), [0x05, 1, 0, 0, 0, 0, 0, 0xf9]);
  assert.deepEqual(decodeLedOnOff(new Uint8Array([0x85, 1, 0, 0, 0, 0, 0, 0])), { mainOn: true, sideOn: false });

  // monsgeek-rgb create_static_color_packet(255, 0, 0):
  // 07 01 04 04 08 FF 00 00 checksum
  const staticRed = buildSetLedParams("main", {
    mode: 1,
    speed: 0, // wire speed = 4
    brightness: 4,
    direction: 0,
    dazzle: true, // flag 0x08
    r: 255,
    g: 0,
    b: 0,
  });
  assert.deepEqual(
    Array.from(staticRed.subarray(0, 9)),
    [0x07, 0x01, 0x04, 0x04, 0x08, 0xff, 0x00, 0x00, 0xe8],
  );
  assert.equal(rongyuanVerifyChecksumBit8(staticRed), true);

  // monsgeek-rgb create_brightness_packet(2):
  // 07 01 04 02 08 FF 00 00 checksum
  const bright2 = buildSetLedParams("main", {
    mode: 1,
    speed: 0,
    brightness: 2,
    direction: 0,
    dazzle: true,
    r: 255,
    g: 0,
    b: 0,
  });
  assert.deepEqual(
    Array.from(bright2.subarray(0, 9)),
    [0x07, 0x01, 0x04, 0x02, 0x08, 0xff, 0x00, 0x00, 0xea],
  );

  // Side LED packet (0x08) + GET_SLEDPARAM (0x88) decode
  const sideSet = buildSetLedParams("side", {
    mode: 2,
    speed: 1, // wire 3
    brightness: 1,
    direction: 1,
    dazzle: true, // 0x18
    r: 10,
    g: 20,
    b: 30,
  });
  assert.deepEqual(Array.from(sideSet.subarray(0, 8)), [0x08, 2, 3, 1, 0x18, 10, 20, 30]);
  assert.equal(rongyuanVerifyChecksumBit8(sideSet), true);

  const sideGet = buildGetLedParams("side");
  assert.equal(sideGet[0], 0x88);
  assert.deepEqual(decodeLedParams(new Uint8Array([0x88, 2, 3, 1, 0x18, 10, 20, 30]), "side"), {
    mode: 2,
    speed: 1,
    brightness: 1,
    direction: 1,
    dazzle: true,
    r: 10,
    g: 20,
    b: 30,
  });

  const direct = buildSetDirectColor(12, 34, 56);
  assert.deepEqual(Array.from(direct.subarray(0, 8)), [0x0e, 12, 34, 56, 0, 0, 0, 0x8b]);
});

test("USERPIC 0x0C 7-chunk framebuffer + 0xF7 busy/ready + 0x8C readback", () => {
  const query = buildQueryBusy();
  assert.deepEqual(Array.from(query.subarray(0, 8)), [0xf7, 0, 0, 0, 0, 0, 0, 0x08]);
  assert.equal(decodeBusyReady(new Uint8Array([0xf7, 0, 0, 0, 0, 1, 0, 0])), true);
  assert.equal(decodeBusyReady(new Uint8Array([0xf7, 0, 0, 0, 0, 0, 0, 0])), false);

  const leds = Array.from({ length: RONGYUAN_USERPIC_LED_SLOTS }, (_, i) => ({
    r: i === 9 ? 0xaa : 1,
    g: i === 9 ? 0xbb : 2,
    b: i === 9 ? 0xcc : 3,
  }));
  const chunks = buildUserPicWriteChunks(leds, 0);
  assert.equal(chunks.length, 7);
  // Chunks 0..5 carry 56 bytes with apply=0; chunk 6 carries 42 bytes with apply=1.
  for (let i = 0; i < 6; i += 1) {
    assert.deepEqual(Array.from(chunks[i]!.subarray(0, 7)), [0x0c, 0x00, 0xff, i, 56, 0, 0]);
    assert.equal(rongyuanVerifyChecksumBit7(chunks[i]!), true);
  }
  assert.deepEqual(Array.from(chunks[6]!.subarray(0, 7)), [0x0c, 0x00, 0xff, 6, 42, 1, 0]);
  assert.equal(rongyuanVerifyChecksumBit7(chunks[6]!), true);
  // LED 9 offset is 9 * 3 = 27 -> payload index 8 + 27 = 35 in chunk 0 (monsgeek-rgb verified)
  assert.deepEqual(Array.from(chunks[0]!.subarray(35, 38)), [0xaa, 0xbb, 0xcc]);

  const single = buildUserPicWriteSingle(9, { r: 0x11, g: 0x22, b: 0x33 });
  assert.deepEqual(Array.from(single.subarray(0, 8)), [0x0c, 9, 0x11, 0x22, 0x33, 0, 0, 0x84]);

  const readReq = buildUserPicReadPage(2, 0);
  assert.deepEqual(Array.from(readReq.subarray(0, 8)), [0x8c, 0, 0xff, 2, 0, 0, 0, 0x72]);
  const reply = new Uint8Array(64);
  reply[8] = 10;
  reply[9] = 20;
  reply[10] = 30;
  const decodedPage = decodeUserPicReadPage(reply);
  assert.equal(decodedPage.length, 18);
  assert.deepEqual(decodedPage[0], { r: 10, g: 20, b: 30 });
});

test("keymap 0x8A/0x0A, Fn 0x90, and macro 0x8B/0x0B encoders/decoders", () => {
  const kmRead = buildKeymapReadPage(1, 3, 1);
  assert.deepEqual(Array.from(kmRead.subarray(0, 8)), [0x8a, 1, 0xff, 3, 1, 0, 0, 0x71]);

  const kmPage = new Uint8Array(64);
  kmPage.set([0x00, 0x02, 0x04, 0x00], 0);
  kmPage.set([0x09, 0x00, 0x01, 0x00], 4);
  const kmDecoded = decodeKeymapReadPage(kmPage);
  assert.equal(kmDecoded.length, 16);
  assert.deepEqual(kmDecoded[0], { kind: 0, modifier: 2, usage: 4, extra: 0 });
  assert.deepEqual(kmDecoded[1], { kind: 9, modifier: 0, usage: 1, extra: 0 });

  const fullKm = Array.from({ length: RONGYUAN_KEYMAP_SLOT_COUNT }, (_, idx) => ({
    kind: 0,
    modifier: 0,
    usage: idx === 0 ? 0x29 : 0x04,
    extra: 0,
  }));
  const kmWrites = buildKeymapWriteChunks(1, fullKm, 0);
  assert.equal(kmWrites.length, RONGYUAN_KEYMAP_WRITE_CHUNK_COUNT);
  assert.equal(kmWrites[0]![0], 0x0a);
  assert.equal(kmWrites[0]![1], 1);
  assert.equal(kmWrites[0]![2], 0);
  assert.equal(kmWrites[0]![3], 56);
  assert.equal(kmWrites[0]![4], 0);
  assert.equal(kmWrites[9]![3], 8);
  assert.equal(kmWrites[9]![4], 1);
  assert.deepEqual(Array.from(kmWrites[0]!.subarray(8, 12)), [0, 0, 0x29, 0]);
  assert.equal(rongyuanVerifyChecksumBit7(kmWrites[9]!), true);

  const fnRead = buildFnReadPage(0, 2);
  assert.deepEqual(Array.from(fnRead.subarray(0, 8)), [0x90, 0, 0xff, 2, 0, 0, 0, 0x6e]);

  const macroEvents = [
    { action: "down" as const, hidUsage: 0x04, delayMs: 25 },
    { action: "up" as const, hidUsage: 0x04, delayMs: 300 },
  ];
  const macroBuf = encodeMacroEvents(macroEvents);
  assert.deepEqual(decodeMacroEvents(macroBuf), macroEvents);

  const macroReads = buildMacroReadPage(3, 2);
  assert.deepEqual(Array.from(macroReads.subarray(0, 8)), [0x8b, 3, 2, 0, 0, 0, 0, 0x6f]);

  const macroWrites = buildMacroWriteChunks(3, macroBuf);
  assert.equal(macroWrites.length, 1);
  assert.deepEqual(Array.from(macroWrites[0]!.subarray(0, 5)), [0x0b, 3, 0, 56, 1]);
  assert.equal(rongyuanVerifyChecksumBit7(macroWrites[0]!), true);
  assert.deepEqual(Array.from(macroWrites[0]!.subarray(8, 16)), [2, 0, 0, 0, 1, 0x04, 25, 0]);
});

test("magnetism 0xE5/0x65, 0x1D/0x9D, and calibration encoders/decoders", () => {
  const readAct = buildMagneticReadPage(RONGYUAN_MAG_SUBOP.pressTravel, 2);
  assert.deepEqual(Array.from(readAct.subarray(0, 8)), [0xe5, 0, 1, 2, 0, 0, 0, 0x17]);

  const page = new Uint8Array(64);
  page[0] = 0xfa;
  page[1] = 0x00; // 250
  page[62] = 0x2c;
  page[63] = 0x01; // 300
  const decodedU16 = decodeMagneticReadPageU16(page);
  assert.equal(decodedU16.length, 32);
  assert.equal(decodedU16[0], 250);
  assert.equal(decodedU16[31], 300);

  const modePage = new Uint8Array(64);
  modePage[5] = RONGYUAN_MAG_KEY_MODE.snapTap;
  assert.equal(decodeMagneticReadPageU8(modePage)[5], 7);

  const slotWrite = buildMagneticWriteSlotU16(RONGYUAN_MAG_SUBOP.liftTravel, 10, 267, true);
  assert.deepEqual(Array.from(slotWrite.subarray(0, 10)), [0x65, 1, 0, 10, 1, 0, 0, 0x8e, 0x0b, 0x01]);
  assert.equal(rongyuanVerifyChecksumBit7(slotWrite), true);

  const modeSlot = buildMagneticWriteSlotU8(4, RONGYUAN_MAG_KEY_MODE.dks, true);
  assert.deepEqual(Array.from(modeSlot.subarray(0, 9)), [0x65, 7, 0, 4, 1, 0, 0, 0x8e, 2]);

  const col = Array.from({ length: RONGYUAN_MAG_SLOT_COUNT }, (_, i) => (i === 127 ? 400 : 280));
  const bulkLast = buildMagneticWritePageU16(RONGYUAN_MAG_SUBOP.rtPress, 4, col, true);
  assert.deepEqual(Array.from(bulkLast.subarray(0, 8)), [0x65, 2, 1, 4, 1, 0, 0, 0x92]);
  // Page 4 starts at slot 112; slot 127 is offset 15 -> 8 + 15*2 = 38..39 -> 400 (0x0190)
  assert.equal(bulkLast[38], 0x90);
  assert.equal(bulkLast[39], 0x01);

  assert.equal(buildGetKeyMagMode()[0], 0x9d);
  assert.equal(decodeKeyMagMode(new Uint8Array([0x9d, 2, 0, 0, 0, 0, 0, 0])), 2);
  assert.deepEqual(Array.from(buildSetKeyMagMode(2).subarray(0, 8)), [0x1d, 2, 0, 0, 0, 0, 0, 0xe0]);

  assert.equal(buildGetMagCalibration()[0], 0x9c);
  assert.deepEqual(Array.from(buildSetMagCalibration(true, false).subarray(0, 8)), [0x1c, 1, 0, 0, 0, 0, 0, 0xe2]);
  assert.deepEqual(Array.from(buildSetMagCalibration(false, true).subarray(0, 8)), [0x1e, 0, 0, 0, 0, 0, 0, 0xe1]);
});

test("PID and dev_id catalog lookup and exclusions", () => {
  assert.equal(isRongyuanCandidatePid(0x3151, 0x5030), true);
  assert.equal(isRongyuanCandidatePid(0x3151, 0x502f), true);
  assert.equal(isRongyuanCandidatePid(0x3151, 0x5026), true);
  assert.equal(isRongyuanCandidatePid(0x38ee, 0x0009), true);
  assert.equal(isRongyuanCandidatePid(0x046a, 0x0141), true);
  assert.equal(isRongyuanCandidatePid(0x3151, 0x502a), false); // DFU bootloader
  assert.equal(isRongyuanCandidatePid(0x3151, 0x4015), false); // K85 YC3121

  const fun60 = lookupRongyuanDeviceById(2307);
  assert.equal(fun60?.brand, "MonsGeek");
  assert.equal(fun60?.displayName, "FUN60 Ultra");
  assert.equal(fun60?.productId, 0x5030);

  const pid = lookupRongyuanPid(0x3151, 0x4010);
  assert.equal(pid?.brandHint, "Epomaker");
  assert.equal(pid?.variant, "legacy");
});
