import { strict as assert } from "node:assert";
import test from "node:test";
import { createDiscovery, mergePointers, resolveHeadset } from "./discovery.ts";

test("startup and opening a device share one scan and a rejected scan can be retried", async () => {
  let calls = 0;
  const scan = createDiscovery(async () => {
    if (++calls === 1) throw new Error("disconnected");
    return calls;
  });
  const first = scan();
  assert.equal(first, scan());
  await assert.rejects(first);
  assert.equal(await scan(), 2);
});

test("discovery adds a new mouse but reconciles titles, aliases and disconnected entries", () => {
  const pointer = {id: "hidpp:C548:02", name: "MX Master 3S", connection: "Receiver"};
  const [live] = mergePointers([], [pointer]);
  assert.ok(live);
  assert.equal(live.percent, null);
  const saved = {...live, key:"logi:unit:abc", model:"Logitech MX Master 3S", name:"Desk", connected:false};
  const devices = mergePointers([saved], [pointer]);
  assert.equal(devices.length,1);
  assert.equal(devices[0]?.name,"Desk");
  assert.equal(devices[0]?.connected,true);
  assert.equal(mergePointers([saved], [pointer,{...pointer,id:"hidpp:C548:01"}]).length,2);
});

test("an unnamed receiver battery entry on the mouse's slot becomes that mouse", () => {
  const battery = {
    key: "logi:C548:2", model: "Logitech wireless device", name: "Logitech wireless device", kind: "keyboard" as const,
    via: "Logitech receiver", percent: 90, charging: false, asleep: false, connected: true,
    timeToEmptyMin: null, headsetId: null,
  };
  const pointer = {id: "hidpp:C548:02", name: "MX Master 3S", connection: "Logitech Receiver (Slot 2)"};
  const devices = mergePointers([battery], [pointer]);
  assert.equal(devices.length, 1);
  assert.equal(devices[0]?.name, "MX Master 3S");
  assert.equal(devices[0]?.kind, "mouse");
  assert.equal(devices[0]?.percent, 90);
  assert.equal(mergePointers([{...battery, key: "logi:C548:3"}], [pointer]).length, 2);
});

test("selecting a battery-only headset never takes another headset's controls", () => {
  const offline = {key: "receiver-1", headsetId: null};
  const other = {key: "receiver-2", headsetId: "online"};
  assert.equal(resolveHeadset([other, offline], offline), offline);
  assert.equal(resolveHeadset([other], offline), undefined);
  assert.equal(resolveHeadset([other], {...other, key: "old"}), other);
  const connected = {...offline, headsetId: "new"};
  assert.equal(resolveHeadset([other, connected], offline), connected);
  assert.equal(resolveHeadset([other, offline], connected), offline);
});
