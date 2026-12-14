import assert from "node:assert/strict";
import test from "node:test";

import {
  buildHubManagedContext,
  isHubManagedHubDevice,
  isHubManagedSidebarDevice,
  isHubManagedUnrecognizedDevice,
  mergeHubCards,
} from "./hub-managed.ts";

test("hides MX Master 3S and headsets managed by the Hub Home", () => {
  const context = buildHubManagedContext(
    true,
    {
      updatedAtMs: 1000,
      batteryDevices: [
        {
          key: "logi:b034:ff",
          name: "MX Master 3S",
          via: "Bolt Receiver",
          kind: "mouse",
          percent: 90,
          level: "Full",
          detail: "",
          charging: false,
          asleep: false,
          connected: true,
          millivolts: 4000,
          graceSec: 0,
        },
      ],
      headsets: [
        {
          id: "0x046d:0x0af7",
          status: "success",
          device: "PRO X 2 LIGHTSPEED",
          vendor: "Logitech",
          product: "PRO X 2 LIGHTSPEED",
          idVendor: "0x046d",
          idProduct: "0x0af7",
          capabilities: [],
          capabilitiesStr: [],
          batteryStatus: "BATTERY_AVAILABLE",
          batteryLevel: 80,
          timeToEmptyMin: null,
          chatmix: null,
          equalizerPresets: {},
        },
      ],
      batteryHubAvailable: true,
      headsetcontrolAvailable: true,
      errors: [],
    },
    [
      {
        id: "hidpp:C548:01",
        name: "MX Master 3S",
        vendor: "Logitech",
        connection: "Bolt Receiver",
        connected: true,
        batteryPercent: null,
        charging: false,
        dpi: 1000,
        dpiMin: 200,
        dpiMax: 8000,
        dpiStep: 50,
        smartShiftSupported: true,
        smartShiftMode: "ratchet",
        smartShiftThreshold: 12,
        smartShiftThresholdMax: 50,
        hiResScroll: true,
        invertScroll: false,
        thumbWheelInvert: false,
        buttons: [],
        activeHost: 1,
        hostCount: 3,
      },
    ],
  );

  assert.equal(
    isHubManagedSidebarDevice(
      { name: "MX Master 3S", vendorId: 0x046d, productId: 0xc548, kind: "mouse" },
      context,
    ),
    true,
  );
  assert.equal(
    isHubManagedSidebarDevice(
      { name: "Razer Viper V3 Pro", vendorId: 0x1532, productId: 0x00c5, kind: "mouse" },
      context,
    ),
    false,
  );
  assert.equal(
    isHubManagedUnrecognizedDevice(
      { name: "PRO X 2 LIGHTSPEED", vendorId: 0x046d, productId: 0x0af7 },
      context,
    ),
    true,
  );
  assert.equal(
    isHubManagedUnrecognizedDevice(
      { name: "Unknown USB Mouse", vendorId: 0x1234, productId: 0x5678 },
      context,
    ),
    false,
  );
});

test("mergeHubCards promotes non-hub WebHID devices to Hub cards and never maps hub-managed devices to OpenMouse", () => {
  const context = buildHubManagedContext(
    true,
    {
      updatedAtMs: 1000,
      batteryDevices: [],
      headsets: [
        {
          id: "0x046d:0x0af7",
          status: "success",
          device: "PRO X 2 LIGHTSPEED",
          vendor: "Logitech",
          product: "PRO X 2 LIGHTSPEED",
          idVendor: "0x046d",
          idProduct: "0x0af7",
          capabilities: [],
          capabilitiesStr: [],
          batteryStatus: "BATTERY_AVAILABLE",
          batteryLevel: 82,
          timeToEmptyMin: null,
          chatmix: null,
          equalizerPresets: {},
        },
      ],
      batteryHubAvailable: true,
      headsetcontrolAvailable: true,
      errors: [],
    },
    [
      {
        id: "hidpp:C548:01",
        name: "MX Master 3S",
        vendor: "Logitech",
        connection: "Logitech Receiver (Slot 1)",
        connected: true,
        batteryPercent: 88,
        charging: false,
        dpi: 1000,
        dpiMin: 200,
        dpiMax: 8000,
        dpiStep: 50,
        smartShiftSupported: true,
        smartShiftMode: "ratchet",
        smartShiftThreshold: 12,
        smartShiftThresholdMax: 50,
        hiResScroll: true,
        invertScroll: false,
        thumbWheelInvert: false,
        buttons: [],
        activeHost: 1,
        hostCount: 3,
      },
    ],
  );

  const hubDevices = [
    {
      key: "hidpp:C548:01",
      pointerId: "hidpp:C548:01",
      model: "MX Master 3S",
      name: "MX Master 3S",
      kind: "mouse",
      via: "Logitech Receiver (Slot 1)",
      percent: 88,
      charging: false,
      asleep: false,
      connected: true,
      timeToEmptyMin: null,
      headsetId: null,
    },
    {
      key: "0x046d:0x0af7",
      model: "PRO X 2 LIGHTSPEED",
      name: "PRO X 2 LIGHTSPEED",
      kind: "headset",
      via: "Logitech",
      percent: 82,
      charging: false,
      asleep: false,
      connected: true,
      timeToEmptyMin: null,
      headsetId: "0x046d:0x0af7",
    },
    {
      key: "razer:00c5:1",
      model: "Razer Viper V3 Pro",
      name: "Razer Viper V3 Pro",
      kind: "mouse",
      via: "2.4 GHz",
      percent: 74,
      charging: false,
      asleep: false,
      connected: true,
      timeToEmptyMin: null,
      headsetId: null,
    },
  ];

  const sidebarDevices = [
    {
      index: 0,
      name: "MX Master 3S",
      detail: "Logitech · Connected",
      selected: false,
      vendorId: 0x046d,
      productId: 0xc548,
      kind: "mouse" as const,
      transport: "bridge" as const,
    },
    {
      index: 1,
      name: "Razer Viper V3 Pro",
      detail: "Razer · Available",
      selected: false,
      vendorId: 0x1532,
      productId: 0x00c5,
      kind: "mouse" as const,
      transport: "webhid" as const,
    },
    {
      index: 2,
      name: "Wooting 60HE",
      detail: "Wooting · Connected",
      selected: true,
      vendorId: 0x31e3,
      productId: 0x1310,
      kind: "keyboard" as const,
      transport: "webhid" as const,
    },
  ];

  const merged = mergeHubCards(hubDevices, sidebarDevices, context);
  // MX Master 3S was skipped (no duplicate), Viper V3 Pro merged into existing BatteryHub card, Wooting 60HE added.
  assert.equal(merged.devices.length, 4);
  assert.equal(isHubManagedHubDevice(merged.devices[0]!, context), true);
  assert.equal(isHubManagedHubDevice(merged.devices[1]!, context), true);
  assert.equal(merged.openMouseByKey.has("hidpp:C548:01"), false);
  assert.equal(merged.openMouseByKey.has("0x046d:0x0af7"), false);

  // Viper V3 Pro kept its BatteryHub battery % and mapped to OpenMouse index 1.
  const viper = merged.devices.find((d) => d.key === "razer:00c5:1");
  assert.ok(viper);
  assert.equal(viper.percent, 74);
  assert.equal(merged.openMouseByKey.get("razer:00c5:1"), 1);

  // Wooting 60HE became a keyboard card mapped to OpenMouse index 2.
  const wooting = merged.devices.find((d) => d.name === "Wooting 60HE");
  assert.ok(wooting);
  assert.equal(wooting.kind, "keyboard");
  assert.equal(merged.openMouseByKey.get(wooting.key), 2);
});
