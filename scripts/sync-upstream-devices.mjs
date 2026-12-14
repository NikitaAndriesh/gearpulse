#!/usr/bin/env node
/**
 * Upstream device sync for Mouse-Head Hub.
 *
 * Collects the VID/PID pairs and model names that the upstream projects we
 * build on already support, compares them with src-tauri/data/devices-db.json
 * and (with --write) merges the new models into that database.
 *
 * Sources:
 *   - HeadsetControl (Sapd/HeadsetControl)   lib/devices/*.hpp
 *   - BatteryHub    (Wireless Device Battery Monitor) src/drivers/*.cpp|h|inc
 *   - OpenMouse     (@openmouse/protocol, @openmouse/keyboard-protocol)
 *                   product catalogues from the installed npm packages
 *
 * Usage:
 *   node scripts/sync-upstream-devices.mjs             # remote sources, report only
 *   node scripts/sync-upstream-devices.mjs --local     # read tmp-dev/upstream/*
 *   node scripts/sync-upstream-devices.mjs --write     # merge new models into the DB
 *   node scripts/sync-upstream-devices.mjs --db <path> # compare against another DB file
 *   node scripts/sync-upstream-devices.mjs --summary-file <path>  # write a Markdown summary
 *
 * Remote mode uses the GitHub API (unauthenticated: 60 requests/hour) and
 * raw.githubusercontent.com. Set GITHUB_TOKEN to raise the limit. A rate limit
 * or a missing source is reported and skipped: it never fails the run.
 *
 * The script has no npm dependencies (Node.js 20+ ESM, global fetch).
 */
import { readFile, readdir, rename, writeFile, mkdir } from "node:fs/promises";
import { existsSync } from "node:fs";
import path from "node:path";
import process from "node:process";

const ROOT = process.cwd();
const DEFAULT_DB_PATH = "src-tauri/data/devices-db.json";
const DB_VERSION = 1;
const LOCAL_UPSTREAM = "tmp-dev/upstream";
const GITHUB_API = "https://api.github.com";
const RAW_GITHUB = "https://raw.githubusercontent.com";
const REQUEST_BATCH = 8;
const MAX_REMOTE_FILES = 400;

const SOURCE_LABELS = {
  headsetcontrol: "HeadsetControl",
  wdbm: "BatteryHub",
  "openmouse-mice": "OpenMouse mice",
  "openmouse-keyboards": "OpenMouse keyboards",
};

/** Vendor macros that HeadsetControl defines outside the device headers. */
const VENDOR_MACROS = new Map([
  ["VENDOR_CORSAIR", 0x1b1c],
  ["VENDOR_LOGITECH", 0x046d],
  ["VENDOR_STEELSERIES", 0x1038],
  ["VENDOR_ROCCAT", 0x1e7d],
  ["VENDOR_AUDEZE", 0x3329],
  ["VENDOR_TESTDEVICE", 0xf00b],
]);

/** Brand spellings used across the three upstream projects. */
const BRANDS = [
  ["8bitdo", "8BitDo"], ["angrymiao", "Angry Miao"], ["angry-miao", "Angry Miao"], ["akko", "Akko"], ["ajazz", "Ajazz"],
  ["asrock", "ASRock"], ["asus", "ASUS"], ["atk", "ATK"], ["attackshark", "Attack Shark"], ["attack-shark", "Attack Shark"],
  ["audeze", "Audeze"], ["aula", "AULA"], ["a4tech", "A4Tech"], ["bloody", "Bloody"], ["beitong", "Beitong"],
  ["cherry", "CHERRY"], ["chimera", "Chimera"], ["coolermaster", "Cooler Master"], ["cooler-master", "Cooler Master"],
  ["corsair", "Corsair"], ["crociris", "Crocis"], ["dareu", "DAREU"], ["darmoshark", "Darmoshark"], ["darkrim", "DARKRIM"],
  ["delux", "Delux"], ["dexp", "DEXP"], ["endgame", "Endgame Gear"], ["endgame-gear", "Endgame Gear"], ["endoffy", "Endorfy"],
  ["epos", "EPOS"], ["eweadn", "EWEADN"], ["fantech", "Fantech"], ["fater", "Fater"], ["fifine", "FIFINE"],
  ["finalmouse", "Finalmouse"], ["flydigi", "Flydigi"], ["fractal", "Fractal"], ["gamesir", "GameSir"], ["gearhub", "GearHub"],
  ["glorious", "Glorious"], ["glorious-classic", "Glorious"], ["glorious-core2", "Glorious"], ["glorious-model-i", "Glorious"],
  ["glorious-sinowealth", "Glorious"], ["gravastar", "GravaStar"], ["grava-star", "GravaStar"], ["gwolves", "G-Wolves"],
  ["g-wolves", "G-Wolves"], ["havit", "Havit"], ["hecate", "Hecate"], ["hyperx", "HyperX"], ["hitscan", "Hitscan"],
  ["holtek", "Holtek"], ["incott", "Incott"], ["instant", "Instant"], ["inphic", "Inphic"], ["jabra", "Jabra"],
  ["jbl", "JBL"], ["keychron", "Keychron"], ["kmart", "Kmart"], ["kochi", "Kochi"], ["ksnake", "K-Snake"],
  ["kysona", "Kysona"], ["lamzu", "Lamzu"], ["lenovo", "Lenovo"], ["leobog", "Leobog"], ["logitech", "Logitech"],
  ["machenike", "Machenike"], ["maono", "Maono"], ["marshall", "Marshall"], ["mchose", "MCHOSE"], ["microsoft", "Microsoft"],
  ["misc", "Misc"], ["moddo", "Moddo"], ["moondrop", "Moondrop"], ["moto", "Motorola"], ["motospeed", "Motospeed"],
  ["msi", "MSI"], ["niceboy", "Niceboy"], ["ninjutso", "Ninjutso"], ["nothing", "Nothing"], ["nuphy", "NuPhy"],
  ["nzxt", "NZXT"], ["orbital", "Orbital"], ["plantronics", "Poly"], ["poly", "Poly"], ["pulsar", "Pulsar"],
  ["pwnage", "Pwnage"], ["qcy", "QCY"], ["raigor", "Raigor"], ["rapoo", "Rapoo"], ["rawm", "RAWM"],
  ["razer", "Razer"], ["redgear", "Redgear"], ["redragon", "Redragon"], ["roccat", "ROCCAT"], ["arbiter", "Arbiter Studio"],
  ["rog", "ASUS ROG"], ["rongyuan", "Rongyuan"], ["royal-kludge", "Royal Kludge"], ["royal_kludge", "Royal Kludge"],
  ["ryunix", "Ryunix"], ["scyrox", "Scyrox"], ["sharkoon", "Sharkoon"], ["semico", "Semico"], ["sennheiser", "Sennheiser"],
  ["sinowealth", "Sinowealth"], ["solakaka", "Solakaka"], ["sonix", "Sonix"], ["sony", "Sony"], ["sprime", "SPRIME"],
  ["steam", "Steam"], ["steelseries", "SteelSeries"], ["switch", "Nintendo"], ["teevolution", "Teevolution"],
  ["thermaltake", "Thermaltake"], ["turtlebeach", "Turtle Beach"], ["turtle-beach", "Turtle Beach"], ["utechsmart", "UtechSmart"],
  ["valkyrie", "Valkyrie"], ["vaxee", "VAXEE"], ["vgn", "VGN"], ["vortexseries", "Vortex Series"], ["vxe", "VXE"],
  ["waizowl", "WAIZOWL"], ["wallhack", "Wallhack"], ["wlmouse", "WLMouse"], ["wobkey", "Wobkey"], ["wooting", "Wooting"],
  ["xiaomi", "Xiaomi"], ["xiberia", "Xiberia"], ["zebronics", "Zebronics"], ["zenith", "Zenith"], ["zaopin", "Zaopin"],
  ["zaunkoenig", "Zaunkoenig"], ["zowie", "ZOWIE"],
];
BRANDS.sort((a, b) => b[0].length - a[0].length);

/** String literals that show up next to PIDs but are not model names. */
const NOT_MODEL_NAMES = new Set([
  "bluetooth", "usb cable", "2.4 ghz receiver", "2.4 GHz receiver",
  "receiver", "wired", "wireless", "left", "right", "case", "charging",
  "unknown", "unsupported", "mouse", "keyboard", "headset", "gamepad",
  "phone", "speaker", "microphone", "other",
]);

function parseArgs(argv) {
  const opts = { local: false, write: false, dbPath: null, summaryFile: null, help: false };
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === "--local") opts.local = true;
    else if (arg === "--write") opts.write = true;
    else if (arg === "--db" || arg === "--summary-file") {
      const value = argv[index + 1];
      if (!value) throw new Error(`${arg} needs a path`);
      if (arg === "--db") opts.dbPath = value;
      else opts.summaryFile = value;
      index += 1;
    } else if (arg === "--help" || arg === "-h") opts.help = true;
    else throw new Error(`Unknown argument: ${arg}`);
  }
  return opts;
}

function usage() {
  return [
    "Usage: node scripts/sync-upstream-devices.mjs [options]",
    "",
    "  --local                Read tmp-dev/upstream instead of the GitHub API",
    "  --write                Merge newly discovered models into the devices DB",
    "  --db <path>            Devices DB to compare against (default: src-tauri/data/devices-db.json)",
    "  --summary-file <path>  Also write a Markdown summary of the new devices",
    "  -h, --help             Show this help",
  ].join("\n");
}

function toPosix(value) {
  return value.split(path.sep).join("/");
}

function hex4(value) {
  return `0x${value.toString(16).padStart(4, "0")}`;
}

function parseHex(value) {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  const text = String(value ?? "").trim();
  if (!/^(?:0x)?[0-9a-f]+$/i.test(text)) return null;
  return parseInt(text.replace(/^0x/i, ""), 16);
}

function brandFromName(name) {
  const lower = name.toLowerCase();
  for (const [key, label] of BRANDS) {
    if (lower === key || lower.startsWith(`${key} `) || lower.startsWith(`${key}-`)) return label;
  }
  return null;
}

function brandFromFileName(filePath) {
  const base = path.posix.basename(filePath).replace(/\.[^.]+$/, "");
  const tokens = base.split(/[_-]/).filter(Boolean);
  for (const token of tokens) {
    const brand = brandFromName(token);
    if (brand) return brand;
  }
  return null;
}

function prettifyToken(token) {
  const mapping = new Map(BRANDS);
  const known = mapping.get(token.toLowerCase());
  if (known) return known;
  return token
    .split(/[-_]+/)
    .filter(Boolean)
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(" ");
}

function looksLikeModelName(value) {
  if (!value || value.length < 3 || value.length > 80) return false;
  if (!/^[A-Z0-9]/.test(value)) return false;
  if (/[:%{}]/.test(value)) return false;
  if (/^https?:/i.test(value)) return false;
  if (NOT_MODEL_NAMES.has(value.toLowerCase())) return false;
  return true;
}

function isGenericModel(value) {
  return /^(?:unknown|device|mouse|keyboard|headset|gamepad|other)$/i.test(value) || /\s(?:mouse|keyboard|headset|device)$/i.test(value);
}

/** Removes // line comments without touching string literals. */
function stripLineComments(text) {
  return text
    .split(/\r?\n/)
    .map((line) => {
      let quote = null;
      for (let index = 0; index < line.length; index += 1) {
        const char = line[index];
        if (quote) {
          if (char === "\\") index += 1;
          else if (char === quote) quote = null;
        } else if (char === '"' || char === "'") {
          quote = char;
        } else if (char === "/" && line[index + 1] === "/") {
          return line.slice(0, index);
        }
      }
      return line;
    })
    .join("\n");
}

function collectIntegerConstants(text) {
  const constants = new Map();
  for (const match of text.matchAll(/\b([A-Za-z_]\w*)\s*=\s*(0x[0-9a-fA-F]{1,4}|\d{1,5})\s*;/g)) {
    const value = parseHex(match[2]);
    if (value !== null && value <= 0xffff) constants.set(match[1], value);
  }
  for (const match of text.matchAll(/#define\s+([A-Za-z_]\w*)\s+(0x[0-9a-fA-F]{1,4}|\d{1,5})\b/g)) {
    const value = parseHex(match[2]);
    if (value !== null && value <= 0xffff) constants.set(match[1], value);
  }
  return constants;
}

function resolveConstantToken(token, maps) {
  const cleaned = token.replace(/^\((.*)\)$/, "$1").trim();
  const literal = parseHex(cleaned);
  if (literal !== null && literal <= 0xffff) return literal;
  for (const map of maps) {
    if (map.has(cleaned)) return map.get(cleaned);
  }
  return null;
}

async function walkFiles(root, accept) {
  const found = [];
  async function visit(directory) {
    let entries;
    try {
      entries = await readdir(directory, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      const absolute = path.join(directory, entry.name);
      if (entry.isDirectory()) {
        if (!entry.name.startsWith(".") && entry.name !== "node_modules") await visit(absolute);
      } else if (entry.isFile() && accept(absolute)) {
        found.push(absolute);
      }
    }
  }
  await visit(root);
  return found;
}

async function readTextSafe(filePath) {
  try {
    return await readFile(filePath, "utf8");
  } catch {
    return null;
  }
}

async function loadDatabase(dbPath) {
  const absolute = path.resolve(ROOT, dbPath);
  if (!existsSync(absolute)) {
    const today = new Date().toISOString().slice(0, 10);
    return {
      absolute, existed: false, isArray: false, document: { version: DB_VERSION, updatedAt: today }, arrayKey: "devices", devices: [],
      warning: `devices DB not found at ${dbPath}; starting from an empty database`,
    };
  }
  const text = (await readFile(absolute, "utf8")).replace(/^\uFEFF/, "");
  let parsed;
  try {
    parsed = JSON.parse(text);
  } catch (error) {
    throw new Error(`devices DB ${dbPath} is not valid JSON: ${error.message}`);
  }
  if (Array.isArray(parsed)) {
    return { absolute, existed: true, isArray: true, document: null, arrayKey: null, devices: parsed, warning: null };
  }
  const arrayKey = ["devices", "entries", "items", "catalog"].find((key) => Array.isArray(parsed?.[key]));
  if (!parsed || typeof parsed !== "object" || !arrayKey) {
    const found = parsed && typeof parsed === "object" ? Object.keys(parsed).join(", ") : typeof parsed;
    throw new Error(`devices DB ${dbPath} must be an array or an object with a "devices" array (found: ${found})`);
  }
  if (parsed.version !== undefined && parsed.version !== DB_VERSION) {
    throw new Error(`devices DB ${dbPath} declares version ${parsed.version}; this script writes version ${DB_VERSION}`);
  }
  return { absolute, existed: true, isArray: false, document: parsed, arrayKey, devices: parsed[arrayKey], warning: null };
}

function readEntryVid(entry) {
  return parseHex(entry?.vid ?? entry?.vendorId ?? entry?.vendor_id);
}

function readEntryPid(entry) {
  return parseHex(entry?.pid ?? entry?.productId ?? entry?.product_id);
}

function entryKey(entry) {
  const vid = readEntryVid(entry);
  const pid = readEntryPid(entry);
  if (vid === null || pid === null) return null;
  return `${vid.toString(16)}:${pid.toString(16)}`;
}

function compareEntries(left, right) {
  const leftBrand = String(left?.brand ?? "").toLowerCase();
  const rightBrand = String(right?.brand ?? "").toLowerCase();
  if (leftBrand !== rightBrand) return leftBrand < rightBrand ? -1 : 1;
  const vidOrder = (readEntryVid(left) ?? 0xffff) - (readEntryVid(right) ?? 0xffff);
  if (vidOrder !== 0) return vidOrder;
  return (readEntryPid(left) ?? 0xffff) - (readEntryPid(right) ?? 0xffff);
}

function databaseKind(kind) {
  if (kind === "gamepad") return "controller";
  if (["headset", "mouse", "keyboard", "controller", "other"].includes(kind)) return kind;
  return "other";
}

function toDatabaseEntry(device) {
  return {
    vid: device.vid,
    pid: device.pid,
    name: device.model,
    brand: device.brand,
    kind: databaseKind(device.kind),
    protocol: device.protocol || "upstream",
    capabilities: [],
  };
}

function mergeDevices(existing, discovered) {
  const devices = existing.map((entry) => ({ ...entry }));
  const byKey = new Map();
  for (const entry of devices) {
    const key = entryKey(entry);
    if (key && !byKey.has(key)) byKey.set(key, entry);
  }
  const existingSorted = devices.every((entry, index) => index === 0 || compareEntries(devices[index - 1], entry) <= 0);

  const created = [];
  for (const device of discovered) {
    const key = entryKey(device);
    if (!key || byKey.has(key)) continue;
    const entry = toDatabaseEntry(device);
    Object.defineProperty(entry, "sources", { value: [device.source], enumerable: false });
    devices.push(entry);
    byKey.set(key, entry);
    created.push(entry);
  }

  if (existingSorted) devices.sort(compareEntries);
  else {
    created.sort(compareEntries);
    devices.splice(devices.length - created.length, created.length, ...created);
  }
  return { devices, added: created };
}

async function saveDatabase(database, devices) {
  const today = new Date().toISOString().slice(0, 10);
  const payload = database.isArray
    ? devices
    : { ...database.document, [database.arrayKey]: devices, updatedAt: today };
  const text = `${JSON.stringify(payload, null, 2)}\n`;
  await mkdir(path.dirname(database.absolute), { recursive: true });
  await writeFile(`${database.absolute}.tmp`, text, "utf8");
  await rename(`${database.absolute}.tmp`, database.absolute);
}

const HEADSETCONTROL_FILE = /^lib\/devices\/[^/]+\.hpp$/;
const HEADSETCONTROL_BASES = new Set([
  "lib/devices/hid_device.hpp", "lib/devices/hid_interface.hpp", "lib/devices/device_utils.hpp",
  "lib/devices/serial_interface.hpp", "lib/devices/headsetcontrol_test.hpp", "lib/devices/logitech.h",
]);

function isHeadsetControlPath(relative) {
  return HEADSETCONTROL_FILE.test(relative) || relative === "lib/device.hpp" || /^lib\/devices\/protocols\/[^/]+\.hpp$/.test(relative);
}

function resolveHeadsetControlVendor(text, relative, files) {
  const sources = [text];
  const visited = new Set([relative]);
  const queue = [{ content: text, relative, depth: 0 }];
  while (queue.length > 0) {
    const current = queue.shift();
    if (current.depth >= 3) continue;
    for (const match of current.content.matchAll(/#include\s+"([^"]+)"/g)) {
      const include = match[1];
      if (!/\.h(?:pp)?$/.test(include)) continue;
      const candidate = path.posix.normalize(path.posix.join(path.posix.dirname(current.relative), include));
      const resolved = [candidate, `lib/devices/${include}`, `lib/${include}`, include].find((key) => files.has(key));
      if (!resolved || visited.has(resolved)) continue;
      visited.add(resolved);
      const content = stripLineComments(files.get(resolved));
      sources.push(content);
      queue.push({ content, relative: resolved, depth: current.depth + 1 });
    }
  }
  const constants = new Map();
  for (const source of sources) {
    for (const [name, value] of collectIntegerConstants(source)) constants.set(name, value);
  }
  for (const [name, value] of VENDOR_MACROS) constants.set(name, value);

  for (const source of sources) {
    const vendorBody = source.match(/getVendorId\(\)[^{]*\{([\s\S]{0,200}?)\}/);
    if (!vendorBody) continue;
    const returned = vendorBody[1].match(/return\s+([^;]+);/);
    if (!returned) continue;
    const value = resolveConstantToken(returned[1], [constants]);
    if (value !== null) return value;
  }

  const vendorConstants = [...text.matchAll(/\b(VENDOR_[A-Z0-9_]+)\s*=\s*(0x[0-9a-fA-F]+)/g)];
  if (vendorConstants.length === 1) {
    const value = parseHex(vendorConstants[0][2]);
    if (value !== null) return value;
  }

  const commentVendor = text.match(/\bVID\s+(?:0x)?([0-9a-fA-F]{4})\b/i);
  if (commentVendor) {
    const value = parseHex(commentVendor[1]);
    if (value !== null) return value;
  }
  return null;
}

function parseProductIds(text) {
  const constants = collectIntegerConstants(text);
  const ids = new Set();

  for (const match of text.matchAll(/\b[A-Z0-9_]*PRODUCT_IDS[A-Z0-9_]*\s*(?:\[[^\]]*\])?\s*\{([\s\S]{0,1200}?)\}/g)) {
    for (const token of match[1].split(",")) {
      const value = resolveConstantToken(token.trim(), [constants]);
      if (value !== null && value !== 0) ids.add(value);
    }
  }

  if (ids.size === 0) {
    const body = text.match(/getProductIds\(\)[^{]*\{([\s\S]{0,800}?)\}\s*;/);
    if (body) {
      for (const match of body[1].matchAll(/0x([0-9a-fA-F]{1,4})/g)) {
        const value = parseInt(match[1], 16);
        if (value !== 0) ids.add(value);
      }
    }
  }
  return [...ids].sort((a, b) => a - b);
}

function extractHeadsetControl(files) {
  const devices = [];
  const skipped = [];

  for (const [relative, source] of files) {
    if (!HEADSETCONTROL_FILE.test(relative)) continue;
    if (HEADSETCONTROL_BASES.has(relative)) continue;
    const text = stripLineComments(source);
    if (!/getDeviceName|getProductIds/.test(text)) continue;

    const nameMatch = text.match(/getDeviceName\(\)[^{]*\{[\s\S]{0,240}?return\s+"([^"]+)"/);
    const briefMatch = text.match(/@brief\s+([^\n*]+)/);
    const model = (nameMatch?.[1] ?? briefMatch?.[1] ?? "").trim();
    if (!model) { skipped.push(`${relative}: no device name`); continue; }
    const productIds = parseProductIds(text);
    if (productIds.length === 0) { skipped.push(`${relative}: no product ids`); continue; }
    const vendorId = resolveHeadsetControlVendor(text, relative, files);
    if (vendorId === null) { skipped.push(`${relative}: no vendor id`); continue; }
    const brand = brandFromName(model) ?? brandFromFileName(relative) ?? "Unknown";
    for (const productId of productIds) {
      const protocol = `headsetcontrol:${path.posix.basename(relative, ".hpp")}`;
      devices.push({ brand, model, kind: "headset", vid: hex4(vendorId), pid: hex4(productId), source: "headsetcontrol", protocol });
    }
  }
  return { devices, skipped };
}

const WDBM_FILE = /^src\/drivers\/[^/]+\.(?:cpp|h|inc)$/;

function collectWdbmVendorIds(text) {
  const vids = new Set();
  for (const match of text.matchAll(/(?:c\.)?vid\s*==\s*0x([0-9a-fA-F]{4})/g)) vids.add(parseInt(match[1], 16));
  for (const match of text.matchAll(/\b(?:constexpr\s+)?(?:USHORT|uint16_t|int)\s+\w*[Vv]id\w*\s*=\s*0x([0-9a-fA-F]{4})/g)) {
    vids.add(parseInt(match[1], 16));
  }
  for (const match of text.matchAll(/#define\s+\w*VID\w*\s+0x([0-9a-fA-F]{4})/g)) vids.add(parseInt(match[1], 16));
  for (const match of text.matchAll(/\b(?:Products|Find|IsClaimed|Claim)\(\s*0x([0-9a-fA-F]{4})/g)) vids.add(parseInt(match[1], 16));
  // Vendor struct rows: { 0xVID, L"prefix:", ... }
  for (const match of text.matchAll(/\{\s*0x([0-9a-fA-F]{4})\s*,\s*L"/g)) vids.add(parseInt(match[1], 16));
  if (vids.size > 0) return vids;
  // Last resort: comment pairs like 03F0:0AB5.
  for (const match of text.matchAll(/\b([0-9a-fA-F]{4}):([0-9a-fA-F]{4})\b/g)) vids.add(parseInt(match[1], 16));
  return vids;
}

function kindFromName(model, filePath) {
  const lower = `${model} ${path.posix.basename(filePath)}`.toLowerCase();
  if (/headset|headphone|earbud|in-?ear|airpods|buds|arctis|cloud |kraken|blackshark|virtuoso|maxwell|nari|barracuda|g435|g533|g535|g930|zone wired/.test(lower)) return "headset";
  if (/keyboard|keychron [qkv]|rainy|wobkey|wooting|nuphy|aula f|a87|a98|f75|f87|f99|deathstalker|blackwidow|huntsman|ornata|cynosa|apex|mx |mchose mix/.test(lower)) return "keyboard";
  if (/gamepad|controller|joy-?con|dualsense|xbox/.test(lower)) return "gamepad";
  if (/speaker|soundbar/.test(lower)) return "speaker";
  const mouseWords = /mouse|mice|g ?pro|viper|deathadder|basilisk|superlight|aerox|rival|xlite|pulsar|scyrox|wlmouse|rapoo|darmoshark|endgame gear|g-wolves|lamzu|vgn|ninjutso|zaopin|hitscan|attack shark|finalmouse|vaxee|zowie|glorious|akitsu/;
  const modelMouse = /keychron m\d|msi (?:clutch|versa)/;
  return mouseWords.test(lower) || modelMouse.test(lower) ? "mouse" : "other";
}

function extractWdbm(files) {
  const devices = [];
  const skipped = [];

  for (const [relative, raw] of files) {
    if (!WDBM_FILE.test(relative)) continue;
    if (/^src\/drivers\/(?:autodetect|drivers)\./.test(relative)) continue;
    const text = stripLineComments(raw);
    const fileVids = collectWdbmVendorIds(text);
    const singleVid = fileVids.size === 1 ? [...fileVids][0] : null;
    const found = new Map();

    const push = (vid, pid, model) => {
      if (vid === null || pid === null || pid === 0 || !looksLikeModelName(model)) return;
      const key = `${vid.toString(16)}:${pid.toString(16)}`;
      if (!found.has(key)) found.set(key, { vid, pid, model: model.trim() });
    };

    // Device tables: { 0xID, 0xID, L"Name", ... }. The leading columns are
    // product ids when the file pins one vendor id (Rapoo's cable/receiver
    // ids, SteelSeries' wired/wireless ids) and a VID/PID pair otherwise.
    for (const match of text.matchAll(/\{([^{}\n]*L"[^"]+"[^{}\n]*)\}/g)) {
      const row = match[1];
      const nameIndex = row.search(/L"/);
      const name = row.match(/L"([^"]+)"/)?.[1];
      if (!name) continue;
      const hexes = [...row.slice(0, nameIndex).matchAll(/0x([0-9a-fA-F]{4})/g)].map((value) => parseInt(value[1], 16));
      if (hexes.length === 0) continue;

      if (singleVid !== null) {
        if (hexes[0] === singleVid && hexes.length >= 2) push(singleVid, hexes[1], name);
        else if (hexes.length === 2) {
          push(singleVid, hexes[0], name);
          push(singleVid, hexes[1], name);
        } else push(singleVid, hexes[0], name);
      } else if (fileVids.size > 1) {
        const vid = hexes.find((value) => fileVids.has(value));
        const pid = vid === undefined ? null : hexes.find((value) => value !== vid && value !== 0xff00);
        if (vid !== undefined && pid !== undefined) push(vid, pid, name);
      } else if (hexes.length >= 2) push(hexes[0], hexes[1], name);
    }

    // Function calls that pass the product id and the model name:
    //   PollFoo(ctx, 0x0528, L"Razer BlackShark V2 Pro (2020)", ...)
    if (singleVid !== null) {
      for (const match of text.matchAll(/\b\w+\([^()\n]*,\s*0x([0-9a-fA-F]{4})\s*,\s*L"([^"]+)"/g)) {
        push(singleVid, parseInt(match[1], 16), match[2]);
      }
    }

    // switch (pid) { case 0xPID: return L"Name"; }
    const lines = text.split("\n");
    for (let index = 0; index < lines.length; index += 1) {
      const line = lines[index];
      if (!/\bcase\s+0x[0-9a-fA-F]{4}/.test(line)) continue;
      const pids = [...line.matchAll(/case\s+0x([0-9a-fA-F]{4})/g)].map((match) => parseInt(match[1], 16));
      let model = null;
      for (let offset = index; offset < Math.min(index + 4, lines.length); offset += 1) {
        if (offset > index && /\bcase\s+0x[0-9a-fA-F]{4}/.test(lines[offset])) break;
        const returned = lines[offset].match(/return\s+L"([^"]+)"/);
        if (returned) {
          model = returned[1];
          break;
        }
      }
      if (!model || singleVid === null) continue;
      for (const pid of pids) push(singleVid, pid, model);
    }

    if (found.size === 0) continue;
    const brand = brandFromFileName(relative) ?? brandFromName([...found.values()][0].model) ?? "Unknown";
    for (const entry of found.values()) {
      const entryBrand = brandFromName(entry.model) ?? brand;
      const protocol = `wdbm:${path.posix.basename(relative, path.posix.extname(relative))}`;
      devices.push({
        brand: entryBrand, model: entry.model, kind: kindFromName(entry.model, relative),
        vid: hex4(entry.vid), pid: hex4(entry.pid), source: "wdbm", protocol,
      });
    }
  }
  return { devices, skipped };
}

function packageDirectory(name) {
  return path.join(ROOT, "node_modules", ...name.split("/"));
}

async function readPackageVersion(packageDir) {
  const text = await readTextSafe(path.join(packageDir, "package.json"));
  if (!text) return "unknown";
  try {
    return JSON.parse(text).version ?? "unknown";
  } catch {
    return "unknown";
  }
}

function collectVendorConstants(texts) {
  const constants = new Map();
  const ambiguous = new Set();
  for (const text of texts) {
    for (const match of text.matchAll(/\b([A-Z][A-Z0-9_]*VENDOR_ID[A-Z0-9_]*)\s*=\s*0x([0-9a-fA-F]{4})\b/g)) {
      const value = parseInt(match[2], 16);
      const name = match[1];
      if (constants.has(name) && constants.get(name) !== value) ambiguous.add(name);
      else constants.set(name, value);
    }
  }
  for (const name of ambiguous) constants.delete(name);
  return constants;
}

function collectVendorObject(texts) {
  const object = new Map();
  for (const text of texts) {
    const block = text.match(/export const VENDOR_ID\s*=\s*\{([\s\S]{0,1200}?)\}/);
    if (!block) continue;
    for (const match of block[1].matchAll(/(\w+)\s*:\s*0x([0-9a-fA-F]{4})/g)) {
      object.set(match[1], parseInt(match[2], 16));
    }
  }
  return object;
}

function resolveOpenMouseVendor(entryText, fallback, vendorConstants, vendorObject) {
  const explicit = entryText.match(/vendorId\s*:\s*([A-Z][A-Z0-9_]*)(?:\.(\w+))?/);
  if (explicit) {
    if (explicit[2] && vendorObject.has(explicit[2])) return vendorObject.get(explicit[2]);
    if (vendorConstants.has(explicit[1])) return vendorConstants.get(explicit[1]);
    if (vendorObject.has(explicit[1])) return vendorObject.get(explicit[1]);
  }
  return fallback;
}

function openMouseBrand(namespace) {
  const key = namespace.toLowerCase();
  const mapped = new Map(BRANDS).get(key);
  if (mapped) return mapped;
  return prettifyToken(namespace);
}

function openMouseNamespace(dist, file) {
  const relative = path.relative(dist, file);
  const [first] = relative.split(path.sep);
  if (first && first !== path.basename(file)) {
    if (!["drivers", "shared", "internal", "compx", "common", "util", "codecs"].includes(first)) return first;
  }
  return path.basename(path.dirname(file));
}

async function extractOpenMouseCatalog(packageName, kind, source) {
  const directory = packageDirectory(packageName);
  if (!existsSync(directory)) {
    return { devices: [], skipped: [], version: "not installed" };
  }
  const version = await readPackageVersion(directory);
  const dist = path.join(directory, "dist");
  if (!existsSync(dist)) return { devices: [], skipped: [], version };

  const files = await walkFiles(dist, (file) => file.endsWith(".js") && !file.endsWith(".map"));
  const documents = [];
  for (const file of files) {
    const text = await readTextSafe(file);
    if (text && text.length < 2_000_000) documents.push({ file, text });
  }
  const texts = documents.map((document) => document.text);
  const vendorConstants = collectVendorConstants(texts);
  const vendorObject = collectVendorObject(texts);
  const namespaceVendors = new Map();
  for (const document of documents) {
    const namespace = openMouseNamespace(dist, document.file);
    const values = namespaceVendors.get(namespace) ?? new Set();
    for (const match of document.text.matchAll(/\b([A-Z][A-Z0-9_]*VENDOR_ID[A-Z0-9_]*)\s*=\s*0x([0-9a-fA-F]{4})/g)) {
      values.add(parseInt(match[2], 16));
    }
    namespaceVendors.set(namespace, values);
  }
  const devices = [];
  const seen = new Set();

  for (const document of documents) {
    const text = document.text;
    const namespace = openMouseNamespace(dist, document.file);
    const brand = openMouseBrand(namespace);

    const candidates = [];
    const entryPattern = /\{[^{}]{0,300}?\bproductId\s*:\s*0x([0-9a-fA-F]{4})[^{}]{0,300}?name\s*:\s*"([^"]+)"/g;
    for (const match of text.matchAll(entryPattern)) {
      candidates.push({ pid: parseInt(match[1], 16), model: match[2], context: match[0] });
    }
    const mapPattern = /\[\s*0x([0-9a-fA-F]{4})\s*,\s*\{([^{}]{0,400}?)name\s*:\s*"([^"]+)"/g;
    for (const match of text.matchAll(mapPattern)) {
      candidates.push({ pid: parseInt(match[1], 16), model: match[3], context: match[0] });
    }
    const keyedPattern = /^\s*0x([0-9a-fA-F]{4})\s*:\s*\{\s*name\s*:\s*"([^"]+)"/gm;
    for (const match of text.matchAll(keyedPattern)) {
      candidates.push({ pid: parseInt(match[1], 16), model: match[2], context: match[0] });
    }

    const vendors = namespaceVendors.get(namespace) ?? new Set();
    const fallbackVendor = vendors.size === 1 ? [...vendors][0] : null;

    for (const candidate of candidates) {
      if (!looksLikeModelName(candidate.model) || candidate.pid === 0) continue;
      const vid = resolveOpenMouseVendor(candidate.context, fallbackVendor, vendorConstants, vendorObject);
      if (vid === null) continue;
      const key = `${vid.toString(16)}:${candidate.pid.toString(16)}`;
      if (seen.has(key)) continue;
      seen.add(key);
      devices.push({
        brand, model: candidate.model.trim(), kind, vid: hex4(vid), pid: hex4(candidate.pid), source,
        protocol: `openmouse:${namespace}`,
      });
    }
  }
  return { devices, skipped: [], version };
}

class GitHubRateLimitError extends Error {}

function githubHeaders() {
  const headers = {
    Accept: "application/vnd.github+json",
    "User-Agent": "mouse-head-hub-upstream-sync",
  };
  if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
  return headers;
}

async function fetchGithubJson(url) {
  const response = await fetch(url, { headers: githubHeaders() });
  if (response.status === 403 || response.status === 429) {
    const remaining = response.headers.get("x-ratelimit-remaining");
    if (remaining === "0" || response.status === 429) {
      const reset = response.headers.get("x-ratelimit-reset");
      const when = reset ? new Date(Number(reset) * 1000).toISOString() : "later";
      throw new GitHubRateLimitError(`GitHub API rate limit reached (resets ${when})`);
    }
  }
  if (!response.ok) throw new Error(`GitHub API ${response.status} for ${url}`);
  return response.json();
}

async function fetchRemoteFiles(owner, repository, accept) {
  const repo = await fetchGithubJson(`${GITHUB_API}/repos/${owner}/${repository}`);
  const ref = repo.default_branch;
  const tree = await fetchGithubJson(
    `${GITHUB_API}/repos/${owner}/${repository}/git/trees/${encodeURIComponent(ref)}?recursive=1`,
  );
  const paths = tree.tree
    .filter((node) => node.type === "blob" && accept(node.path))
    .map((node) => node.path)
    .slice(0, MAX_REMOTE_FILES);

  const files = new Map();
  let failures = 0;
  for (let start = 0; start < paths.length; start += REQUEST_BATCH) {
    const batch = paths.slice(start, start + REQUEST_BATCH);
    const results = await Promise.all(
      batch.map(async (relative) => {
        const encoded = relative.split("/").map(encodeURIComponent).join("/");
        const response = await fetch(`${RAW_GITHUB}/${owner}/${repository}/${encodeURIComponent(ref)}/${encoded}`, {
          headers: { "User-Agent": "mouse-head-hub-upstream-sync" },
        });
        if (!response.ok) return { relative, text: null };
        return { relative, text: await response.text() };
      }),
    );
    for (const result of results) {
      if (result.text === null) failures += 1;
      else files.set(result.relative, result.text);
    }
  }
  return { files, failures, ref, sha: tree.sha };
}

async function collectSharedSource(name, hint) {
  if (!existsSync(path.join(ROOT, "node_modules", ...name.split("/")))) {
    return { devices: [], skipped: [], version: "not installed", note: hint };
  }
  return extractOpenMouseCatalog(name, hint.kind, hint.source);
}

function formatDevice(device) {
  const vid = parseHex(device.vid) ?? 0;
  const pid = parseHex(device.pid) ?? 0;
  const model = device.name ?? device.model ?? "";
  return `${device.brand} - ${model} (${hex4(vid)}:${hex4(pid)}) [${device.kind}]`;
}

function buildSummary({ mode, sources, database, added, skipped, warnings }) {
  const lines = [];
  lines.push("Mouse-Head upstream device sync");
  lines.push(`Mode: ${mode}`);
  lines.push("");
  for (const [key, info] of Object.entries(sources)) {
    if (typeof info.count !== "number") continue;
    const label = SOURCE_LABELS[key] ?? key;
    const suffix = info.version ? ` (v${info.version})` : "";
    lines.push(`  ${label}${suffix}: ${info.count} models`);
  }
  lines.push("");
  lines.push(
    `Database: ${database.path} (${database.count} entries${database.existed ? "" : "; missing, --write creates it"})`,
  );
  lines.push("");
  if (added.length === 0) lines.push("No new devices. The database is up to date.");
  else {
    lines.push(`New devices: ${added.length}`);
    for (const device of added) {
      lines.push(`  + ${formatDevice(device)}${device.sources?.length ? ` - ${device.sources.join(", ")}` : ""}`);
    }
  }
  if (skipped.length > 0) lines.push("", `Skipped ${skipped.length} upstream file(s) that could not be parsed confidently.`);
  for (const warning of warnings) lines.push(`Warning: ${warning}`);
  return lines.join("\n");
}

function buildMarkdownSummary(added, sources) {
  const lines = [];
  if (added.length === 0) {
    lines.push("No new upstream devices: the device database is already up to date.");
  } else {
    lines.push(`### New upstream devices (${added.length})`);
    lines.push("");
    lines.push("| Brand | Model | VID:PID | Kind | Source |");
    lines.push("| --- | --- | --- | --- | --- |");
    const shown = added.slice(0, 150);
    for (const device of shown) {
      const vid = parseHex(device.vid) ?? 0;
      const pid = parseHex(device.pid) ?? 0;
      const model = String(device.name ?? device.model ?? "").replace(/\\/g, "\\\\").replace(/\|/g, "\\|");
      const sources = Array.isArray(device.sources) ? device.sources.join(", ") : "";
      lines.push(`| ${device.brand} | ${model} | \`${hex4(vid)}:${hex4(pid)}\` | ${device.kind} | ${sources} |`);
    }
    if (added.length > shown.length) {
      lines.push("");
      lines.push(`...and ${added.length - shown.length} more, listed in \`src-tauri/data/devices-db.json\`.`);
    }
  }
  lines.push("");
  lines.push("<details><summary>Sources scanned</summary>");
  lines.push("");
  for (const [key, info] of Object.entries(sources)) {
    if (typeof info.count !== "number") continue;
    const label = SOURCE_LABELS[key] ?? key;
    const version = info.version ? ` v${info.version}` : "";
    lines.push(`- ${label}${version}: ${info.count} models`);
  }
  lines.push("");
  lines.push("</details>");
  return `${lines.join("\n")}\n`;
}

async function readLocalUpstreamFiles(root, accept) {
  if (!existsSync(root)) return null;
  const files = new Map();
  const absoluteFiles = await walkFiles(root, accept);
  for (const absolute of absoluteFiles) {
    const text = await readTextSafe(absolute);
    if (text !== null) files.set(toPosix(path.relative(root, absolute)), text);
  }
  return files;
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.help) return console.log(usage());

  const mode = opts.local ? "local" : "remote";
  const warnings = [];
  const parseSkipped = [];
  const allDevices = [];
  const sourceInfo = {};

  // HeadsetControl
  let headsetFiles = null;
  if (opts.local) {
    headsetFiles = await readLocalUpstreamFiles(path.join(ROOT, LOCAL_UPSTREAM, "headsetcontrol"), (file) =>
      /[\\/]lib[\\/](?:device\.hpp|devices[\\/][^\\/]+\.hpp|devices[\\/]protocols[\\/][^\\/]+\.hpp)$/.test(file),
    );
    if (headsetFiles === null) warnings.push(`local HeadsetControl checkout not found at ${LOCAL_UPSTREAM}/headsetcontrol`);
  } else {
    try {
      const remote = await fetchRemoteFiles("Sapd", "HeadsetControl", (relative) => isHeadsetControlPath(relative));
      headsetFiles = remote.files;
      if (remote.failures > 0) warnings.push(`HeadsetControl: ${remote.failures} file(s) could not be downloaded`);
    } catch (error) {
      warnings.push(`HeadsetControl: ${error.message}`);
    }
  }
  if (headsetFiles) {
    const result = extractHeadsetControl(headsetFiles);
    allDevices.push(...result.devices);
    sourceInfo.headsetcontrol = { count: result.devices.length };
    parseSkipped.push(...result.skipped.map((entry) => `HeadsetControl ${entry}`));
  } else sourceInfo.headsetcontrol = { count: 0 };

  // BatteryHub
  let wdbmFiles = null;
  if (opts.local) {
    wdbmFiles = await readLocalUpstreamFiles(path.join(ROOT, LOCAL_UPSTREAM, "wdbm"), (file) =>
      /[\\/]src[\\/]drivers[\\/][^\\/]+\.(?:cpp|h|inc)$/.test(file),
    );
    if (wdbmFiles === null) warnings.push(`local BatteryHub checkout not found at ${LOCAL_UPSTREAM}/wdbm`);
  } else {
    try {
      const remote = await fetchRemoteFiles("krisgfx9", "Wireless-Device-Battery-Monitor", (relative) => WDBM_FILE.test(relative));
      wdbmFiles = remote.files;
      if (remote.failures > 0) warnings.push(`BatteryHub: ${remote.failures} file(s) could not be downloaded`);
    } catch (error) {
      warnings.push(`BatteryHub: ${error.message}`);
    }
  }
  if (wdbmFiles) {
    const result = extractWdbm(wdbmFiles);
    allDevices.push(...result.devices);
    sourceInfo.wdbm = { count: result.devices.length };
    parseSkipped.push(...result.skipped.map((entry) => `BatteryHub ${entry}`));
  } else sourceInfo.wdbm = { count: 0 };

  // OpenMouse catalogues (installed npm packages, refreshed by npm update).
  const mice = await collectSharedSource("@openmouse/protocol", { kind: "mouse", source: "openmouse-mice" });
  if (mice.devices.length > 0) allDevices.push(...mice.devices);
  else if (mice.version === "not installed") warnings.push("@openmouse/protocol is not installed");
  sourceInfo["openmouse-mice"] = { count: mice.devices.length, version: mice.version };

  const keyboards = await collectSharedSource("@openmouse/keyboard-protocol", { kind: "keyboard", source: "openmouse-keyboards" });
  if (keyboards.devices.length > 0) allDevices.push(...keyboards.devices);
  else if (keyboards.version === "not installed") warnings.push("@openmouse/keyboard-protocol is not installed");
  sourceInfo["openmouse-keyboards"] = { count: keyboards.devices.length, version: keyboards.version };

  // Collapse duplicates across sources before comparing with the database.
  const unique = new Map();
  for (const device of allDevices) {
    const vid = parseHex(device.vid);
    const pid = parseHex(device.pid);
    if (vid === null || pid === null) continue;
    const key = `${vid.toString(16)}:${pid.toString(16)}`;
    const current = unique.get(key);
    if (!current) {
      unique.set(key, { ...device, vid: hex4(vid), pid: hex4(pid) });
      continue;
    }
    const sources = new Set([...(current.sources ?? [current.source]), device.source]);
    if (isGenericModel(current.model) && !isGenericModel(device.model)) {
      unique.set(key, {
        ...device,
        brand: device.brand === "Unknown" ? current.brand : device.brand,
        vid: hex4(vid),
        pid: hex4(pid),
        sources: [...sources],
      });
    } else {
      current.sources = [...sources];
    }
  }
  const discovered = [...unique.values()];

  const databasePath = opts.dbPath ?? DEFAULT_DB_PATH;
  let database;
  try {
    database = await loadDatabase(databasePath);
  } catch (error) {
    console.error(`\n${error.message}\n`);
    process.exitCode = 1;
    return;
  }
  if (database.warning) warnings.push(database.warning);

  const { devices: merged, added } = mergeDevices(database.devices, discovered);
  if (process.env.SYNC_DEBUG) {
    for (const entry of parseSkipped) console.error(`skipped: ${entry}`);
  }
  const summary = buildSummary({
    mode,
    sources: sourceInfo,
    database: { path: databasePath, count: merged.length, existed: database.existed },
    added,
    skipped: parseSkipped,
    warnings,
  });

  console.log(`\n${summary}\n`);

  if (opts.summaryFile) {
    const absolute = path.resolve(ROOT, opts.summaryFile);
    await mkdir(path.dirname(absolute), { recursive: true });
    await writeFile(absolute, buildMarkdownSummary(added, sourceInfo), "utf8");
    console.log(`Summary written to ${opts.summaryFile}`);
  }

  if (opts.write) {
    if (added.length === 0 && database.existed) {
      console.log("Database unchanged; nothing written.");
    } else {
      await saveDatabase(database, merged);
      console.log(`Wrote ${merged.length} entries to ${databasePath}${added.length > 0 ? ` (${added.length} new)` : ""}.`);
      if (!database.existed) console.log("The database did not exist before this run and was created.");
    }
  }
}

main().catch((error) => {
  console.error(`sync-upstream-devices failed: ${error.message}`);
  process.exitCode = 1;
});
