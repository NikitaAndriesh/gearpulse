import { strict as assert } from "node:assert";
import test from "node:test";
import { existsSync } from "node:fs";
import { assignmentControls, deviceLayout, thumb } from "./deviceLayouts.ts";

test("match device models and receiver IDs without assuming a family shares a diagram", () => {
  const lookup = (model: string, headsetId: string | null = null) => deviceLayout({model, headsetId});
  assert.equal(lookup("Logitech MX Master 3S for Mac")?.views.length, 3);
  assert.equal(lookup("PRO X 2 LIGHTSPEED")?.photo, lookup("", "0x046D:0x0AF7")?.photo);
  assert.equal(lookup("MX Master 3"), undefined);
  assert.equal(lookup("PRO X"), undefined);
  assert.equal(lookup(""), undefined);
});

test("each control has a distinct ID and lies within its own device photo", () => {
  for (const model of [
    "MX Master 3S",
    "Logitech G PRO X 2 LIGHTSPEED",
    "Manba One",
    "Sony DualSense Wireless Controller",
    "Sony DualSense Edge Wireless Controller",
    "Xbox Elite Wireless Controller Series 2",
    "Nintendo Switch Pro Controller",
  ]) {
    const layout = deviceLayout({model, headsetId: null});
    assert.ok(layout);
    const ids = new Set<number>();
    for (const view of layout.views) {
      assert.ok(existsSync(new URL("../../public/devices/" + view.image + ".png", import.meta.url)));
      for (const point of view.points) {
        assert.ok(point.xy.every(percent => percent >= 0 && percent <= 100));
        assert.ok(!ids.has(point.id));
        ids.add(point.id);
      }
    }
  }
});

test("keep additional reported buttons without inventing a thumb wheel or a diagram", () => {
  const buttons = [80, 81, 251, 252].map(cid => ({ cid, target: cid, allowed: [cid] }));
  const controls = assignmentControls({buttons, thumbWheelInvert: null});
  assert.deepEqual(controls.map(p => p.id), [80, 81, 251, 252]);
  assert.equal(controls.find(p => p.id === 251)?.title[0], "Button 251");
  assert.deepEqual(assignmentControls({buttons: [], thumbWheelInvert: false}).map(p => p.id), [thumb]);
});
