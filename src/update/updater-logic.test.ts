import assert from "node:assert/strict";
import test from "node:test";
import {
  SKIPPED_VERSION_STORAGE_KEY,
  STARTUP_UPDATE_DELAY_MS,
  UPDATE_CHECK_INTERVAL_MS,
  classifyUpdateError,
  clearSkippedVersion,
  computeDownloadPercent,
  formatByteSize,
  getSkippedVersion,
  isVersionSkipped,
  normalizeVersion,
  saveSkippedVersion,
  scheduleUpdateChecks,
  shouldPromptUpdate,
  type SchedulerLike,
  type StorageLike,
} from "./updater-logic.ts";

function createMemoryStorage(initial: Record<string, string> = {}): StorageLike {
  const map = new Map<string, string>(Object.entries(initial));
  return {
    getItem: (key) => map.get(key) ?? null,
    setItem: (key, value) => {
      map.set(key, value);
    },
    removeItem: (key) => {
      map.delete(key);
    },
  };
}

interface FakeTimer {
  id: number;
  kind: "timeout" | "interval";
  nextAt: number;
  intervalMs: number;
  handler: () => void;
}

function createFakeScheduler(): {
  scheduler: SchedulerLike;
  advanceBy: (ms: number) => void;
  activeCount: () => number;
} {
  let now = 0;
  let nextId = 1;
  const timers = new Map<number, FakeTimer>();

  const scheduler: SchedulerLike = {
    setTimeout(handler, delayMs) {
      const id = nextId++;
      timers.set(id, {
        id,
        kind: "timeout",
        nextAt: now + delayMs,
        intervalMs: 0,
        handler,
      });
      return id;
    },
    clearTimeout(id) {
      timers.delete(id as number);
    },
    setInterval(handler, intervalMs) {
      const id = nextId++;
      timers.set(id, {
        id,
        kind: "interval",
        nextAt: now + intervalMs,
        intervalMs,
        handler,
      });
      return id;
    },
    clearInterval(id) {
      timers.delete(id as number);
    },
  };

  function advanceBy(ms: number): void {
    const target = now + ms;
    while (true) {
      let earliest: FakeTimer | null = null;
      for (const timer of timers.values()) {
        if (timer.nextAt <= target && (!earliest || timer.nextAt < earliest.nextAt)) {
          earliest = timer;
        }
      }
      if (!earliest) break;
      now = earliest.nextAt;
      if (earliest.kind === "timeout") {
        timers.delete(earliest.id);
        earliest.handler();
      } else {
        earliest.nextAt = now + earliest.intervalMs;
        earliest.handler();
      }
    }
    now = target;
  }

  return {
    scheduler,
    advanceBy,
    activeCount: () => timers.size,
  };
}

test("version normalization and skip persistence round-trip in storage", () => {
  const storage = createMemoryStorage();
  assert.equal(getSkippedVersion(storage), null);
  assert.equal(normalizeVersion(" v0.2.0 "), "0.2.0");

  saveSkippedVersion(storage, "v0.2.0");
  assert.equal(storage.getItem(SKIPPED_VERSION_STORAGE_KEY), "0.2.0");
  assert.equal(getSkippedVersion(storage), "0.2.0");

  assert.equal(isVersionSkipped("0.2.0", getSkippedVersion(storage)), true);
  assert.equal(isVersionSkipped("V0.2.0", getSkippedVersion(storage)), true);
  assert.equal(isVersionSkipped("0.2.1", getSkippedVersion(storage)), false);

  clearSkippedVersion(storage);
  assert.equal(getSkippedVersion(storage), null);
  assert.equal(isVersionSkipped("0.2.0", getSkippedVersion(storage)), false);
});

test("shouldPromptUpdate hides skipped versions for background checks but shows them on manual checks", () => {
  assert.equal(shouldPromptUpdate("0.2.0", "0.2.0", "background"), false);
  assert.equal(shouldPromptUpdate("v0.2.0", "0.2.0", "background"), false);
  assert.equal(shouldPromptUpdate("0.3.0", "0.2.0", "background"), true);
  assert.equal(shouldPromptUpdate("0.2.0", "0.2.0", "manual"), true);
});

test("storage errors never throw during read/write/clear", () => {
  const brokenStorage: StorageLike = {
    getItem() {
      throw new Error("denied");
    },
    setItem() {
      throw new Error("quota");
    },
    removeItem() {
      throw new Error("denied");
    },
  };
  assert.equal(getSkippedVersion(brokenStorage), null);
  assert.doesNotThrow(() => saveSkippedVersion(brokenStorage, "0.2.0"));
  assert.doesNotThrow(() => clearSkippedVersion(brokenStorage));
});

test("scheduleUpdateChecks waits 10 s on startup, then checks every 6 h, and cancels cleanly", () => {
  const fake = createFakeScheduler();
  let checks = 0;

  const stop = scheduleUpdateChecks(fake.scheduler, () => {
    checks += 1;
  });

  fake.advanceBy(STARTUP_UPDATE_DELAY_MS - 1);
  assert.equal(checks, 0);

  fake.advanceBy(1);
  assert.equal(checks, 1);

  fake.advanceBy(UPDATE_CHECK_INTERVAL_MS - 1);
  assert.equal(checks, 1);

  fake.advanceBy(1);
  assert.equal(checks, 2);

  fake.advanceBy(UPDATE_CHECK_INTERVAL_MS);
  assert.equal(checks, 3);

  stop();
  assert.equal(fake.activeCount(), 0);
  fake.advanceBy(UPDATE_CHECK_INTERVAL_MS * 2);
  assert.equal(checks, 3);
});

test("scheduleUpdateChecks cleans up if disposed before the initial 10 s delay", () => {
  const fake = createFakeScheduler();
  let checks = 0;

  const stop = scheduleUpdateChecks(fake.scheduler, () => {
    checks += 1;
  });
  fake.advanceBy(2_000);
  stop();
  assert.equal(fake.activeCount(), 0);

  fake.advanceBy(UPDATE_CHECK_INTERVAL_MS);
  assert.equal(checks, 0);
});

test("classifyUpdateError distinguishes unconfigured, offline, and unexpected errors", () => {
  assert.equal(classifyUpdateError(new Error("plugin updater not found")), "unconfigured");
  assert.equal(classifyUpdateError("EmptyEndpoints: no endpoints configured"), "unconfigured");
  assert.equal(classifyUpdateError("missing field `pubkey`"), "unconfigured");
  assert.equal(classifyUpdateError("https://github.com/{{OWNER}}/gearpulse"), "unconfigured");

  assert.equal(classifyUpdateError(new Error("anything"), false), "offline");
  assert.equal(classifyUpdateError(new Error("error sending request for url")), "offline");
  assert.equal(classifyUpdateError("Connection timed out"), "offline");

  assert.equal(classifyUpdateError(new Error("signature verification failed"), true), "error");
});

test("computeDownloadPercent and formatByteSize handle known and unknown lengths", () => {
  assert.equal(computeDownloadPercent(512, null), null);
  assert.equal(computeDownloadPercent(512, 0), null);
  assert.equal(computeDownloadPercent(50, 200), 25);
  assert.equal(computeDownloadPercent(250, 200), 100);
  assert.equal(formatByteSize(512 * 1024), "512 KB");
  assert.equal(formatByteSize(12.5 * 1024 * 1024), "12.5 MB");
});
