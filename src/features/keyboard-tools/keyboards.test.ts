import test from "node:test";
import assert from "node:assert/strict";
import { groupKeyboards, mergeKeyboardCards, acceptsSource } from "./keyboards.ts";
import type { RawKeyboardInfo } from "./types.ts";

const device = (handle: string, containerId: string | null) => ({
  handle, containerId, vid: 0x1a2c, pid: 0x4fe8, vidPid: "1A2C:4FE8", name: "USB Keyboard",
  interfacePath: "HID#VID_1A2C&PID_4FE8&MI_01&COL0" + handle + "#B&2BD9901&0&000" + handle + "#{guid}", transport: "USB / HID"
});

test("one card per physical unit accepts every handle on that unit only", () => {
  const interfaces = ["1","2","3","4","5"].map(h => device(h,"A"));
  const grouped = groupKeyboards([...interfaces, device("6","B"), {...device("7","A"),vidPid:"1111:2222"}]);
  assert.equal(grouped.length, 3);
  const unit = grouped.find(item=>acceptsSource(item,"1"));
  assert.equal(unit?.interfaces.length,5);
  assert.ok(acceptsSource(unit, "5"));
  assert.ok(!acceptsSource(unit, "6"));
  assert.ok(!acceptsSource(undefined, "1"));
  assert.notEqual(unit?.name,grouped.find(item=>acceptsSource(item,"6"))?.name);
});

test("fallback combines sibling collections but never arbitrary unknown handles", () => {
  assert.equal(groupKeyboards([device("1",null),device("2",null)]).length,1);
  assert.equal(groupKeyboards(["1","2"].map(h=>({...device(h,null),interfacePath:""}))).length,2);
});

test("one vendor workspace consumes only its own keyboard card", () => {
  const groups = groupKeyboards([device("1","A"),device("2","B")]);
  const { devices, sources } = mergeKeyboardCards(
    [{kind:"keyboard",key:"vendor",name:"Custom",model:"Custom"}], groups, new Map([["vendor","1A2C:4FE8"]]));
  assert.equal(devices.length,2);
  assert.equal(sources.get("vendor")?.id, groups[0].id);
  assert.equal(sources.get(devices[1].key)?.id, groups[1].id);
});

test("owner's PC: one USB Keyboard card, no virtual RID keyboard, no Logitech receiver", () => {
  const kb = (handle: string, path: string, name = "HID Keyboard Device"): RawKeyboardInfo => ({
    handle, name, vid: 0x1a2c, pid: 0x4fe8, vidPid: "1A2C:4FE8", transport: "USB / HID",
    interfacePath: path, containerId: "{4b1c2a4f-f60e-11f1-b3a9-806e6f6e6963}",
  });
  const groups = groupKeyboards([
    kb("1", "\\\\?\\HID#VID_1A2C&PID_4FE8&MI_01&Col05#b&2bd9901&0&0004#{884b}"),
    kb("2", "\\\\?\\HID#VID_1A2C&PID_4FE8&MI_00#b&2694d6c3&0&0000#{884b}"),
    { handle: "3", name: "Standard Keyboard", vid: null, pid: null, vidPid: null, transport: "HID",
      interfacePath: "\\\\?\\Microsoft Keyboard RID\\0", containerId: null },
    { handle: "4", name: "USB Receiver", vid: 0x046d, pid: 0xc548, vidPid: "046D:C548", transport: "USB / HID",
      interfacePath: "\\\\?\\HID#VID_046D&PID_C548&MI_00#a&605cc9b&0&0000#{884b}", containerId: "{4b1c2a48}" },
  ]);
  assert.equal(groups.length, 1);
  assert.equal(groups[0]?.name, "USB Keyboard");
  assert.equal(groups[0]?.interfaces.length, 2);
});
