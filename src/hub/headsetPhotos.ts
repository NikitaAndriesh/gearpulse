// Local offline product photos for verified headset models and USB IDs.
// Match order: explicit model rules first (so shared VID:PIDs resolve to the
// reported model), then exact unambiguous VID:PID entries.

interface PhotoRule {
  photo: string;
  matchesModel: (model: string) => boolean;
  ids?: readonly string[];
}

const NON_HEADSET_RE = /\b(mouse|mice|keyboard|keypad|mousepad|superlight|superstrike|tkl|rapid|dex|receiver|dongle)\b/i;

const RULES: readonly PhotoRule[] = [
  // --- Logitech G & ASTRO ---
  {
    photo: "logitech-pro-x-2.png",
    ids: ["0x046d:0x0af7"],
    matchesModel: (m) => /^(?:logitech\s+)?(?:g\s+)?pro\s*x\s*2(?:\s+lightspeed)?(?:\s+wireless)?(?:\s+gaming\s+headset)?$/i.test(m),
  },
  {
    photo: "headsets/logitech-g-pro-x-3-lightspeed.png",
    ids: ["0x046d:0x0b45"],
    matchesModel: (m) => /^(?:logitech\s+)?(?:g\s+)?pro\s*x\s*3(?:\s+lightspeed)?(?:\s+wireless)?(?:\s+gaming\s+headset)?$/i.test(m),
  },
  {
    photo: "headsets/logitech-g-pro-x-wireless.png",
    matchesModel: (m) => /^(?:logitech\s+)?(?:g\s+)?pro\s*x\s+wireless(?:\s+lightspeed)?(?:\s+gaming\s+headset)?$/i.test(m),
  },
  {
    photo: "headsets/logitech-g-pro-x.png",
    matchesModel: (m) => /^(?:logitech\s+)?(?:g\s+)?pro\s*x(?:\s+se)?(?:\s+wired)?(?:\s+gaming\s+headset)?$/i.test(m),
  },
  {
    photo: "headsets/logitech-g522-lightspeed.png",
    ids: ["0x046d:0x0b18"],
    matchesModel: (m) => /\bg\s*522(?:\s+lightspeed)?\b/i.test(m),
  },
  {
    photo: "headsets/logitech-g535.png",
    ids: ["0x046d:0x0ac4"],
    matchesModel: (m) => /\bg\s*535\b/i.test(m),
  },
  {
    photo: "headsets/logitech-g733.png",
    matchesModel: (m) => /^(?:logitech\s+)?g\s*733(?:\s+lightspeed)?(?:\s+rgb)?(?:\s+wireless)?(?:\s+gaming\s+headset)?$/i.test(m),
  },
  {
    photo: "headsets/logitech-g935.png",
    ids: ["0x046d:0x0a87"],
    matchesModel: (m) => /^(?:logitech\s+)?g\s*935(?:\s+wireless)?(?:\s+gaming\s+headset)?$/i.test(m),
  },
  {
    photo: "headsets/logitech-g432.png",
    matchesModel: (m) => /^(?:logitech\s+)?g\s*432(?:\s+7\.1)?(?:\s+wired)?(?:\s+gaming\s+headset)?$/i.test(m),
  },
  {
    photo: "headsets/logitech-astro-a50-gen-5.png",
    matchesModel: (m) => /\bastro\s+a50\s+gen\s*5\b/i.test(m),
  },
  {
    photo: "headsets/logitech-astro-a50-x.png",
    ids: ["0x046d:0x0b1c"],
    matchesModel: (m) => /\bastro\s+a50\s*x\b/i.test(m),
  },
  {
    photo: "headsets/logitech-astro-a50-gen-4.png",
    ids: ["0x9886:0x002c"],
    matchesModel: (m) => /\bastro\s+a50\s+(?:gen\s*4|base\s+station\s+gen\s*4)\b/i.test(m),
  },
  {
    photo: "headsets/logitech-astro-a20-x.png",
    ids: ["0x046d:0x0b2e", "0x046d:0x0b35"],
    matchesModel: (m) => /\bastro\s+a20\s*x\b/i.test(m),
  },

  // --- SteelSeries Arctis ---
  {
    photo: "headsets/steelseries-arctis-nova-pro-wireless.png",
    ids: ["0x1038:0x12e0", "0x1038:0x12e5"],
    matchesModel: (m) => /\barctis\s+nova\s+pro\s+wireless\b/i.test(m),
  },
  {
    photo: "headsets/steelseries-arctis-nova-7p.png",
    ids: ["0x1038:0x220a", "0x1038:0x2298", "0x1038:0x22a7"],
    matchesModel: (m) => /\barctis\s+nova\s+7p\b/i.test(m),
  },
  {
    // Same shell as the 7P; the 7 had only a lifestyle photo, no clean cut-out.
    photo: "headsets/steelseries-arctis-nova-7p.png",
    ids: [
      "0x1038:0x2202",
      "0x1038:0x2206",
      "0x1038:0x223a",
      "0x1038:0x2258",
      "0x1038:0x227a",
      "0x1038:0x227e",
      "0x1038:0x229e",
      "0x1038:0x22a1",
      "0x1038:0x22a4",
      "0x1038:0x22a5",
      "0x1038:0x22a9",
      "0x1038:0x22ad",
    ],
    matchesModel: (m) => /\barctis\s+nova\s+7(?:\s+wireless|\s+gen\s*2)?$/i.test(m) || /\barctis\s+nova\s+7\b(?!p|x)/i.test(m),
  },
  {
    photo: "headsets/steelseries-arctis-nova-5.png",
    ids: ["0x1038:0x2232", "0x1038:0x2253"],
    matchesModel: (m) => /\barctis\s+nova\s+(?:\(5\/5x\)|5[xp]?)\b/i.test(m),
  },
  {
    photo: "headsets/steelseries-arctis-nova-3p-wireless.png",
    ids: ["0x1038:0x2269", "0x1038:0x226d"],
    matchesModel: (m) => /\barctis\s+nova\s+3p\b/i.test(m),
  },
  {
    // Same family look as the 3P; the wired Nova 3 had only a lifestyle photo.
    photo: "headsets/steelseries-arctis-nova-3p-wireless.png",
    ids: ["0x1038:0x12ec"],
    matchesModel: (m) => /\barctis\s+nova\s+3(?:\s+wired)?$/i.test(m),
  },
  {
    photo: "headsets/steelseries-arctis-7-plus.png",
    ids: ["0x1038:0x220e", "0x1038:0x2212", "0x1038:0x2216", "0x1038:0x2236"],
    matchesModel: (m) => /\barctis\s+7\+/i.test(m),
  },
  {
    photo: "headsets/steelseries-arctis-7.png",
    ids: ["0x1038:0x12ad"],
    matchesModel: (m) => /^(?:steelseries\s+)?arctis\s+7(?:\s+wireless)?$/i.test(m),
  },
  {
    photo: "headsets/steelseries-arctis-9.png",
    ids: ["0x1038:0x12c2", "0x1038:0x12c4"],
    matchesModel: (m) => /^(?:steelseries\s+)?arctis\s+9(?:\s+wireless)?$/i.test(m),
  },
  {
    photo: "headsets/steelseries-arctis-pro-wireless.png",
    ids: ["0x1038:0x1290"],
    matchesModel: (m) => /\barctis\s+pro\s+wireless\b/i.test(m),
  },
  {
    photo: "headsets/steelseries-arctis-gamebuds.png",
    ids: ["0x1038:0x230a"],
    matchesModel: (m) => /\barctis\s+gamebuds\b/i.test(m),
  },

  // --- HyperX ---
  {
    photo: "headsets/hyperx-cloud-alpha-2-wireless.png",
    ids: ["0x03f0:0x08be"],
    matchesModel: (m) => /\bcloud\s+alpha\s+2(?:\s+wireless)?\b/i.test(m),
  },
  {
    photo: "headsets/hyperx-cloud-alpha-wireless.png",
    ids: ["0x03f0:0x098d"],
    matchesModel: (m) => /\bcloud\s+alpha\s+wireless\b/i.test(m),
  },
  {
    photo: "headsets/hyperx-cloud-alpha-s.png",
    ids: ["0x0951:0x16ed"],
    matchesModel: (m) => /\bcloud\s+alpha\s+s\b/i.test(m),
  },
  {
    photo: "headsets/hyperx-cloud-ii-wireless.png",
    ids: ["0x03f0:0x018b", "0x03f0:0x0696", "0x0951:0x1718"],
    matchesModel: (m) => /\bcloud\s+(?:ii|2)\s+wireless\b/i.test(m),
  },
  {
    photo: "headsets/hyperx-cloud-iii-s-wireless.png",
    ids: ["0x03f0:0x02cc"],
    matchesModel: (m) => /\bcloud\s+(?:iii|3)\s*s\s+wireless\b/i.test(m),
  },
  {
    photo: "headsets/hyperx-cloud-3.png",
    ids: ["0x03f0:0x03cc", "0x03f0:0x089d"],
    matchesModel: (m) => /^(?:hyperx\s+)?cloud\s+(?:iii|3)(?:\s+wired)?(?:\s+gaming\s+headset)?$/i.test(m),
  },
  {
    photo: "headsets/hyperx-cloud-flight-wireless.png",
    ids: ["0x0951:0x16c4", "0x0951:0x1723"],
    matchesModel: (m) => /^(?:hyperx\s+)?cloud\s+flight(?:\s+wireless)?(?:\s+gaming\s+headset)?$/i.test(m),
  },

  // --- Sony INZONE & PULSE 3D ---
  {
    photo: "headsets/sony-inzone-h9-ii.png",
    ids: ["0x054c:0x0fa8"],
    matchesModel: (m) => /\binzone\s+h9\s*(?:ii|2)\b/i.test(m),
  },
  {
    photo: "headsets/sony-inzone-h5.png",
    ids: ["0x054c:0x0ebf"],
    matchesModel: (m) => /\binzone\s+h5\b/i.test(m),
  },
  {
    photo: "headsets/sony-inzone-buds.png",
    ids: ["0x054c:0x0ec2"],
    matchesModel: (m) => /\binzone\s+buds\b/i.test(m),
  },
  {
    photo: "headsets/sony-pulse-3d.png",
    ids: ["0x054c:0x0d5e"],
    matchesModel: (m) => /\bpulse\s*3d\b/i.test(m),
  },

  // --- Audeze ---
  {
    photo: "headsets/audeze-maxwell-2.png",
    ids: ["0x3329:0x4b29", "0x3329:0x4b28", "0x3329:0x4ba9"],
    matchesModel: (m) => /\bmaxwell\s*2\b/i.test(m),
  },
  {
    photo: "headsets/audeze-maxwell.png",
    ids: ["0x3329:0x4b19", "0x3329:0x4b18", "0x3329:0x4b1a", "0x3329:0x4b1e"],
    matchesModel: (m) => /^(?:audeze\s+)?maxwell(?:\s+wireless\s+gaming\s+headset)?$/i.test(m),
  },
];

/**
 * Resolve an exact local offline headset photo path (relative to `public/devices/`)
 * from a reported model name and optional USB `VID:PID` identifier.
 * Returns `undefined` when no verified exact-model asset exists.
 */
export function headsetPhoto(model: string, headsetId: string | null): string | undefined {
  const cleanModel = model.trim().replace(/\s+/g, " ");
  if (cleanModel && !NON_HEADSET_RE.test(cleanModel)) {
    const byModel = RULES.find((rule) => rule.matchesModel(cleanModel));
    if (byModel) return byModel.photo;
  }

  const cleanId = headsetId?.trim().toLowerCase() ?? "";
  if (cleanId) {
    const byId = RULES.find((rule) => rule.ids?.includes(cleanId));
    if (byId) return byId.photo;
  }

  return undefined;
}
