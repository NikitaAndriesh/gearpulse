import assert from "node:assert/strict";
import test from "node:test";

import {
  collectUnrecognizedDevices,
  loadUnrecognizedDeviceChoice,
  resetUnrecognizedDevicesForTests,
  saveUnrecognizedDeviceChoice,
  unrecognizedDeviceKey,
} from "./unrecognized-devices.ts";

function installMemoryStorage(): void {
  const store = new Map<string, string>();
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => {
        store.set(key, value);
      },
      removeItem: (key: string) => {
        store.delete(key);
      },
    },
  });
}

test("persists and restores unrecognized device classification choices", (t) => {
  installMemoryStorage();
  resetUnrecognizedDevicesForTests();
  t.after(() => {
    resetUnrecognizedDevicesForTests();
    Reflect.deleteProperty(globalThis, "localStorage");
  });

  const device = { vendorId: 0x1234, productId: 0xabcd, productName: "Mystery Mouse" } as HIDDevice;
  const key = unrecognizedDeviceKey(device);

  assert.equal(loadUnrecognizedDeviceChoice(key), null);
  saveUnrecognizedDeviceChoice(key, "mouse");
  resetUnrecognizedDevicesForTests();
  assert.equal(loadUnrecognizedDeviceChoice(key), "mouse");

  saveUnrecognizedDeviceChoice(key, "ignore");
  assert.equal(loadUnrecognizedDeviceChoice(key), "ignore");

  saveUnrecognizedDeviceChoice(key, null);
  assert.equal(loadUnrecognizedDeviceChoice(key), null);
});

test("collectUnrecognizedDevices deduplicates collections and skips recognized VID:PIDs", (t) => {
  installMemoryStorage();
  resetUnrecognizedDevicesForTests();
  t.after(() => {
    resetUnrecognizedDevicesForTests();
    Reflect.deleteProperty(globalThis, "localStorage");
  });

  const recognizedMouse = { vendorId: 0x1532, productId: 0x00c5 };
  const unknown = [
    // Sibling HID collection of the recognized Razer mouse: must be excluded.
    { vendorId: 0x1532, productId: 0x00c5, productName: "Razer Mouse" } as HIDDevice,
    // Two HID collections of one unrecognized headset: must collapse to one row.
    { vendorId: 0x0999, productId: 0x0001, productName: "Studio Headset" } as HIDDevice,
    { vendorId: 0x0999, productId: 0x0001, productName: "Studio Headset" } as HIDDevice,
    // Zero-id virtual device: must be ignored.
    { vendorId: 0, productId: 0, productName: "Virtual" } as HIDDevice,
  ];

  saveUnrecognizedDeviceChoice(unrecognizedDeviceKey(unknown[1]!), "headset");
  const list = collectUnrecognizedDevices(unknown, [recognizedMouse]);
  assert.equal(list.length, 1);
  assert.deepEqual(list[0], {
    key: "2457:1:Studio Headset",
    name: "Studio Headset",
    vendorId: 0x0999,
    productId: 0x0001,
    classification: "headset",
  });
});
