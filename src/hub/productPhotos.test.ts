import { strict as assert } from "node:assert";
import test from "node:test";
import { readFileSync, statSync } from "node:fs";
import { productPhoto, photoKey } from "./productPhotos.ts";
import type { DeviceDb } from "./types.ts";

test("all catalog artwork resolves to local image files or the diagram fallback", () => {
  const db: DeviceDb = JSON.parse(readFileSync("src-tauri/data/devices-db.json", "utf8"));
  let photos = 0;
  for (const d of db.devices) {
    const image = productPhoto({model: d.name, kind: d.kind, headsetId: d.kind === "headset" ? d.vid + ":" + d.pid : null});
    if (!image) continue;
    assert.match(image, /^(?:[a-z0-9-]+\/)?[a-z0-9-]+\.(?:png|jpg|webp)$/i);
    assert.ok(statSync("public/devices/" + image).size > 0, d.name);
    photos++;
  }
  assert.ok(photos >= 293, "bundled catalog coverage");
});

test("model names distinguish devices sharing a receiver and local artwork stays scoped", () => {
  const shared = {kind: "headset", headsetId: "0x046d:0x0b1c"};
  const gen5 = {...shared, model: "Logitech ASTRO A50 Gen 5"};
  const x = {...shared, model: "Logitech ASTRO A50 X"};
  assert.equal(productPhoto(gen5), "headsets/logitech-astro-a50-gen-5.png");
  assert.equal(productPhoto(x), "headsets/logitech-astro-a50-x.png");
  assert.notEqual(photoKey(x), photoKey(gen5));
  assert.equal(productPhoto({...shared, model: "Unknown", headsetId: null}), undefined);
  assert.equal(productPhoto({...shared, model: "Logitech G633/G635/G733/G933/G935", headsetId: null}), undefined);
});
