/**
 * Rongyuan RY5088 (VID 0x3151 and OEM rebrand VIDs) keyboard PID and dev_id catalog.
 *
 * Ported for interoperability from:
 * - dot-agi/ry5088-flasher (MIT License, Copyright (c) 2026 Pratyush Shukla)
 *   flasher/data/ry5088_devices.json (291 RY5088 entries) & docs/hardware.md
 * - Lightning-13/monsgeek-rgb (MIT License)
 *   monsgeek_rgb/devices.py (0x3151:0x5026 wireless / 0x3151:0x502F wired)
 * - OpenRGB RoyuanKeyboardControllerDetect.cpp (SPDX-License-Identifier: GPL-2.0-or-later)
 *   Controllers/RoyuanKeyboardController/RoyuanKeyboardControllerDetect.cpp
 * - PashOK7/HallJoy (AGPL-3.0)
 *   docs/current/ATTACK_SHARK_FAMILY_SUPPORT_2026-09-20.md (Attack Shark RY5088 dev_id registry)
 *
 * Status: experimental - untested on physical hardware in GearPulse.
 */

export const RONGYUAN_VENDOR_ID = 0x3151;
export const RONGYUAN_CONFIG_USAGE_PAGE = 0xffff;
export const RONGYUAN_CONFIG_USAGE = 0x0002;
export const RONGYUAN_FEATURE_REPORT_ID = 0x00;
export const RONGYUAN_FEATURE_REPORT_SIZE = 64;

/** DFU bootloader PID (usage page 0xFF01) — never claimed by the normal-mode driver. */
export const RONGYUAN_DFU_PRODUCT_ID = 0x502a;
/** YiChip YC3121 Attack Shark K85 PID — handled by AttackSharkKeyboardClient. */
export const RONGYUAN_YC3121_K85_PRODUCT_ID = 0x4015;
/** Attack Shark R82 HE PID & GET_INFOR dev_id — already handled by AttackSharkR82KeyboardClient. */
export const RONGYUAN_R82_HE_PRODUCT_ID = 0x502d;
export const RONGYUAN_R82_HE_DEVICE_ID = 2844;

export type RongyuanTransportKind = "wired" | "wireless24" | "tri-mode" | "unknown";
export type RongyuanProtocolVariant = "ry5088" | "akko-b" | "legacy";

export interface RongyuanPidEntry {
  readonly vendorId: number;
  readonly productId: number;
  readonly brandHint: string;
  readonly modelHint: string;
  readonly transport: RongyuanTransportKind;
  readonly variant: RongyuanProtocolVariant;
  readonly source: string;
}

/**
 * Known USB VID:PID pairs for the Rongyuan RY5088 family (and documented sibling
 * Akko B / Epomaker Rongyuan PIDs). Because RY5088 shares PIDs such as 0x5030,
 * 0x5029, 0x502D, and 0x502F across hundreds of models, runtime identification
 * must read `GET_INFOR` (`0x8F`) and look up `dev_id` in `RONGYUAN_DEVICE_CATALOG`.
 */
export const RONGYUAN_KNOWN_PIDS: readonly RongyuanPidEntry[] = [
  // Primary VID 0x3151 (Rongyuan / MonsGeek / Akko / Attack Shark / Epomaker / Skyloong / Ajazz / Gamakay / etc.)
  { vendorId: 0x3151, productId: 0x5025, brandHint: "EWEADN", modelHint: "DEEP68 / RY5088", transport: "wired", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x3151, productId: 0x5026, brandHint: "MonsGeek", modelHint: "FUN60 Pro (2.4 GHz)", transport: "wireless24", variant: "ry5088", source: "monsgeek-rgb" },
  { vendorId: 0x3151, productId: 0x5029, brandHint: "Rongyuan", modelHint: "RY5088 Shared PID (Skyloong / Gamakay / Epomaker / Attack Shark)", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher + OpenRGB" },
  { vendorId: 0x3151, productId: 0x502d, brandHint: "Rongyuan", modelHint: "RY5088 Shared PID (Attack Shark / MonsGeek / Ajazz / EWEADN)", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher + HallJoy" },
  { vendorId: 0x3151, productId: 0x502e, brandHint: "MonsGeek", modelHint: "FUN60 (No-Light 1K)", transport: "wired", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x3151, productId: 0x502f, brandHint: "Rongyuan", modelHint: "RY5088 Shared PID (MonsGeek FUN60 Pro / Attack Shark / Ajazz)", transport: "wired", variant: "ry5088", source: "ry5088-flasher + monsgeek-rgb" },
  { vendorId: 0x3151, productId: 0x5030, brandHint: "Rongyuan", modelHint: "RY5088 Shared PID (MonsGeek M1 V5 / FUN60 Max/Ultra / Akko / Attack Shark)", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher + HallJoy" },
  { vendorId: 0x3151, productId: 0x5033, brandHint: "Rongyuan", modelHint: "RY5088 Mechanical 8K (FF101 / GVSTONE)", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x3151, productId: 0x5054, brandHint: "VGN / Rongyuan", modelHint: "RY5088 Wireless (Wired)", transport: "wired", variant: "ry5088", source: "GearPulse vgn.rs" },
  { vendorId: 0x3151, productId: 0x5055, brandHint: "VGN / Rongyuan", modelHint: "RY5088 Wireless (2.4 GHz Dongle)", transport: "wireless24", variant: "ry5088", source: "GearPulse vgn.rs" },
  // Legacy / B-series Rongyuan VID 0x3151 entries documented in OpenRGB (lighting 0x07/0x87 only)
  { vendorId: 0x3151, productId: 0x4003, brandHint: "Akko", modelHint: "3068B Plus / PC75B Plus / Dukharo VN66", transport: "tri-mode", variant: "akko-b", source: "OpenRGB" },
  { vendorId: 0x3151, productId: 0x4010, brandHint: "Epomaker", modelHint: "TH80 Pro / RT100 (USB)", transport: "wired", variant: "legacy", source: "OpenRGB" },
  { vendorId: 0x3151, productId: 0x4011, brandHint: "Epomaker", modelHint: "TH80 Pro / RT100 (2.4 GHz Dongle)", transport: "wireless24", variant: "legacy", source: "OpenRGB" },
  // OEM rebrand VIDs using RY5088 silicon (from ry5088_devices.json)
  { vendorId: 0x046a, productId: 0x012d, brandHint: "Cherry", modelHint: "MX 8.2 (RY5088 8K)", transport: "wired", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x046a, productId: 0x0141, brandHint: "Cherry", modelHint: "K5 TMR (RY5088 8K)", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x374a, productId: 0xa213, brandHint: "VKMS", modelHint: "VK MAG75 Lite", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x374a, productId: 0xa216, brandHint: "VKMS", modelHint: "VK MAG75 Pro", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x374a, productId: 0xa219, brandHint: "VKMS", modelHint: "VK99 Gaming", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x374a, productId: 0xa225, brandHint: "VKMS", modelHint: "VK MAG68", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x374a, productId: 0xa228, brandHint: "VKMS", modelHint: "NB68", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x374a, productId: 0xa236, brandHint: "VKMS", modelHint: "NB68 Max", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x379a, productId: 0x1803, brandHint: "Hator", modelHint: "GEO65HE / K2405 / HTK Series", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x38ee, productId: 0x0001, brandHint: "MonsGeek / Akko", modelHint: "Shine68", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
  { vendorId: 0x38ee, productId: 0x0009, brandHint: "MonsGeek / Akko", modelHint: "Shine68 / FUN68 ISO", transport: "tri-mode", variant: "ry5088", source: "ry5088-flasher" },
];

/** Excluded PIDs on VID 0x3151 that belong to DFU, mice, or non-RY5088 YC3121 controllers. */
export const RONGYUAN_EXCLUDED_PIDS: ReadonlySet<number> = new Set([
  RONGYUAN_DFU_PRODUCT_ID,      // 0x502A AT32F405 DFU bootloader
  RONGYUAN_YC3121_K85_PRODUCT_ID, // 0x4015 Attack Shark K85 (YC3121)
  0x5002,                       // Rongyuan mice
  0x5038,                       // PAN1082 2.4G dongle normal (hardware.md)
  0x5039,                       // PAN1082 2.4G dongle bootloader (hardware.md)
  // shortcut: 0x5029 is shared by RY5088 keyboards and vendor-page mice, so it is not auto-claimed;
  // upgrade by probing GET_INFOR dev_id before choosing the keyboard driver.
  0x5029,
]);

export interface RongyuanDeviceRecord {
  readonly devId: number;
  readonly vendorId: number;
  readonly productId: number;
  readonly company: string;
  readonly brand: string;
  readonly displayName: string;
  readonly internalName: string;
}

type CompactRecord = readonly [
  devId: number,
  vendorId: number,
  productId: number,
  company: string,
  displayName: string,
  internalName: string,
];

const BRAND_NORMALIZATION: Readonly<Record<string, string>> = {
  monsgeek: "MonsGeek",
  akko: "Akko",
  attackshark: "Attack Shark",
  epomaker: "Epomaker",
  skyloong: "Skyloong",
  ajazzmouse: "Ajazz",
  eweadnv: "EWEADN",
  gamakay2: "GamaKay",
  yunzii: "Yunzii",
  hator: "Hator",
  cherry: "Cherry",
  rongyuan: "Rongyuan",
  kiiboom: "KiiBoom",
  magegee: "MageGee",
  delux: "Delux",
  titanhub: "TitanHub",
  vkms: "VKMS",
  vgnneon: "VGN",
  keydous: "Keydous",
  mambasnake: "Mambasnake",
  freewolf: "FreeWolf",
  veekos: "Veekos",
  "腹灵": "FL Esports",
  "凯酷": "Keycool",
  "蚂蚁电竞": "ANTGAMER",
  "蝴蝶": "Butterfly",
};

export function normalizeRongyuanBrand(company: string): string {
  const trimmed = company.trim();
  if (!trimmed) return "Rongyuan";
  const mapped = BRAND_NORMALIZATION[trimmed.toLowerCase()];
  if (mapped) return mapped;
  return trimmed;
}

const RAW_DEVICE_CATALOG: readonly CompactRecord[] = [
  [2494, 0x046a, 0x012d, "cherry", "MX8.2", "ry5088_cherrymx82_8k_8k"],
  [2626, 0x046a, 0x0141, "cherry", "K5", "ry5088_cherry_k5_tmr_8k_dm"],
  [2578, 0x3151, 0x5025, "EWEADNV", "DEEP68", "ry5088_x111_8k_1k"],
  [2116, 0x3151, 0x5029, "TITANHUB", "TITAN68HE", "ry5088_mk636_dm_8k_hall"],
  [2220, 0x3151, 0x5029, "TITANHUB", "TITAN60", "ry5088_mk658_dm_8k_hall"],
  [2278, 0x3151, 0x5029, "rongyuan", "KF068", "ry5088_xs_kf068_dm_8k"],
  [2334, 0x3151, 0x5029, "gamakay2", "TK75-HE", "ry5088_tk75_1m_8k_hall"],
  [2338, 0x3151, 0x5029, "rongyuan", "KF068", "ry5088_xs_2338"],
  [2344, 0x3151, 0x5029, "凯酷", "KC68", "ry5088_kc68rt_dm"],
  [2352, 0x3151, 0x5029, "MonsGeek", "FUN60 Ultra", "ry5088_fun60ultra_8k_dm_dfn4"],
  [2501, 0x3151, 0x5029, "gamakay2", "TK75-HE", "ry5088_tk75_8k_dm_hall"],
  [2554, 0x3151, 0x5029, "EWEADNV", "ZAP68Ultra", "ry5088_zap68ultra_8k_dm"],
  [2563, 0x3151, 0x5029, "DELUX", "RTS1 V2", "ry5088_rts1v2_dm_hall_8k"],
  [2600, 0x3151, 0x5029, "MonsGeek", "FUN60 PRO", "ry5088_akko_fun60_1m_8k"],
  [2608, 0x3151, 0x5029, "AJAZZMOUSE", "AK680MC", "ry5088_ak680mce_8k_dm"],
  [2653, 0x3151, 0x5029, "EWEADNV", "DEEP80", "ry5088_fq_x110c_1m_8k"],
  [2664, 0x3151, 0x5029, "腹灵", "K268", "ry5088_k268_dm_8k"],
  [2674, 0x3151, 0x5029, "Skyloong", "GK61", "ry5088_gk61_dm_8k"],
  [2681, 0x3151, 0x5029, "Skyloong", "GK68", "ry5088_jz_gk68_dm_8k"],
  [2699, 0x3151, 0x5029, "腹灵", "Blend HE", "ry5088_k2402_dm_8k"],
  [2708, 0x3151, 0x5029, "腹灵", "K239 UK", "ry5088_k239_8k_dm_uk"],
  [2711, 0x3151, 0x5029, "EWEADNV", "DEEP68", "ry5088_x111c_1m_8k"],
  [2723, 0x3151, 0x5029, "rongyuan", "K67", "ry5088_mopao_k67_1m_8k"],
  [2737, 0x3151, 0x5029, "rongyuan", "Lomz 75S", "ry5088_mk25031_dm_8k"],
  [2749, 0x3151, 0x5029, "腹灵", "K239 US", "ry5088_k239_8k_dm"],
  [2762, 0x3151, 0x5029, "EPOMAKER", "HE68 Llte", "ry5088_hf_kf109_1m_8k"],
  [2763, 0x3151, 0x5029, "rongyuan", "MK129", "ry5088_gzs_mk129us_1m_8k"],
  [2764, 0x3151, 0x5029, "BOYIH60", "H60Pro", "ry5088_dyh_cz61_dm_8k"],
  [2773, 0x3151, 0x5029, "GT60", "GT60", "ry5088_xz_wooting60he_1m_8k"],
  [2802, 0x3151, 0x5029, "SUPER68", "SUPER75", "ry5088_kf304_dm_8k"],
  [2816, 0x3151, 0x5029, "TITANHUB", "Storm68", "ry5088_nbd_mk25033_stom68_1m_8k"],
  [2834, 0x3151, 0x5029, "YUNZII", "Gaming Keyboard", "ry5088_nbd_mk825_1m_8k"],
  [2836, 0x3151, 0x5029, "Veekos", "Shine60", "ry5088_shine60_dm_8k"],
  [2848, 0x3151, 0x5029, "MageGee", "Gaming Keyboard", "ry5088_nbd_mk826_1m_8k"],
  [2866, 0x3151, 0x5029, "SPYSELF", "H60", "ry5088_yh_h60_1m_8k"],
  [2875, 0x3151, 0x5029, "BOYIH60", "H60Pro", "ry5088_dyh_cz61_dm_8k_uk"],
  [2879, 0x3151, 0x5029, "SUPER68", "SUPER68", "ry5088_hf_kf068_1m_8k"],
  [2883, 0x3151, 0x5029, "EPOMAKER", "HE68 Llte", "ry5088_hf_kf109_1m_8k"],
  [2886, 0x3151, 0x5029, "KiiBoom", "Cybrix29", "ry5088_wa_mmdkm29c_1m_8k_ry1049e"],
  [2897, 0x3151, 0x5029, "rongyuan", "X68 Pro", "ry5088_hf_kf109_ak8668_1m_8k"],
  [2899, 0x3151, 0x5029, "rongyuan", "Gaming Keyboard", "ry5088_nbd_mk25051b_1m_8k"],
  [2912, 0x3151, 0x5029, "GTUNE", "GMK-82", "ry5088_zw_gmk82jp_1m_8k"],
  [2929, 0x3151, 0x5029, "AttackShark", "X60", "ry5088_nbd_mk666v2_1m_8k"],
  [2939, 0x3151, 0x5029, "AIM1Keys", "MATATAKI (US)", "ry5088_mk825_dm_hall_8k"],
  [2942, 0x3151, 0x5029, "AttackShark", "X65", "ry5088_sg_sg9023_1m_8k"],
  [2955, 0x3151, 0x5029, "EWEADNV", "Deep68", "ry5088_fq_x111v2_deep68_1m_8k"],
  [2957, 0x3151, 0x5029, "DNS", "GP87HE", "ry5088_k228_8k_dm"],
  [2960, 0x3151, 0x5029, "NyfterUG", "Nyf HE 61K", "ry5088_osd_dk61he_ry1049e_1m_8k"],
  [2969, 0x3151, 0x5029, "rongyuan", "Mage x ZM", "ry5088_xz_MagexZM_1M_8K"],
  [2981, 0x3151, 0x5029, "rongyuan", "GM870Pro", "ry5088_xg985_dm_8k"],
  [2982, 0x3151, 0x5029, "AttackShark", "R86PROHE", "ry5088_sg_sg8967_1m_8k"],
  [2991, 0x3151, 0x5029, "rongyuan", "FK51D2", "ry5088_afd_fk51d2_1m_8k"],
  [2996, 0x3151, 0x5029, "rongyuan", "Gaming Keyboard", "ry5088_nbd_mk812_1m_8k_ry1049es"],
  [2998, 0x3151, 0x5029, "rongyuan", "Gaming Keyboard", "ry5088_nbd_mk811_1m_8k_ry1049es"],
  [3017, 0x3151, 0x5029, "rongyuan", "MAG-68 HE", "ry5088_nbd_mk25057_1m_8k_ry1049es"],
  [3032, 0x3151, 0x5029, "咪星人H60", "H60", "ry5088_dyh_1m_8k_ry1049e"],
  [3033, 0x3151, 0x5029, "咪星人H60", "H60", "ry5088_dyh_uk_1m_8k_ry1049e"],
  [3035, 0x3151, 0x5029, "EWEADNV", "ZAP68", "ry5088_zdm_zap68_v2_1m_8k"],
  [3043, 0x3151, 0x5029, "rongyuan", "Phantom X68RB", "ry5088_yx_k80_1m_8k_v400"],
  [3044, 0x3151, 0x5029, "rongyuan", "Phantom X68PG", "ry5088_yx_x68pg_ry1049e_1m_8k"],
  [3063, 0x3151, 0x5029, "rongyuan", "FK51H0-B", "ry5088_aifotu_1m_8k"],
  [3067, 0x3151, 0x5029, "rongyuan", "Gaming Keyboard", "ry5088_nbd_1m_8k_ry1049es"],
  [3075, 0x3151, 0x5029, "rongyuan", "GK75", "ry5088_kf304b_1m_8k"],
  [3078, 0x3151, 0x5029, "IDJ", "H60HE", "ry5088_dyh_1m_8k_ry1049e"],
  [3079, 0x3151, 0x5029, "IDJ", "H60HE", "ry5088_dyh_uk_1m_8k_ry1049e"],
  [3087, 0x3151, 0x5029, "rongyuan", "CX68-2", "ry5088_cx_1m_8k_ry1049es"],
  [3088, 0x3151, 0x5029, "Hammerwolf", "Hammerwolf", "ry5088_frm_fk5m_1m_8k_ry1049es"],
  [3089, 0x3151, 0x5029, "PIIFOXDRIVER", "Defender 75", "ry5088_hf_1m_8k_ry1049e"],
  [3091, 0x3151, 0x5029, "MonsGeek", "FUN68", "ry5088_akko_fun68_8k_1m"],
  [3096, 0x3151, 0x5029, "蝴蝶", "B87", "ry5088_zdm_b87_1m_8k"],
  [3099, 0x3151, 0x5029, "MonsGeek", "Verve68", "ry5088_akko_k0038_1m_8k_3099"],
  [3113, 0x3151, 0x5029, "akko", "MOD007 V5 HE", "ry5088_akko_mod007_v5_he_1m_8k"],
  [3123, 0x3151, 0x5029, "AttackShark", "R85HE", "ry5088_halljoy_r85he"],
  [3131, 0x3151, 0x5029, "akko", "5087S V2 HE", "ry5088_akko_5087bv2he_1m_8k"],
  [3236, 0x3151, 0x5029, "MC68MAX", "MC68MAX", "ry5088_hjk685_8k_dm"],
  [3463, 0x3151, 0x5029, "MonsGeek", "Verve68", "ry5088_akko_k0038_1m_8k"],
  [3743, 0x3151, 0x5029, "AttackShark", "R98HE", "ry5088_halljoy_r98he"],
  [3754, 0x3151, 0x5029, "AttackShark", "R98PRO", "ry5088_halljoy_r98pro"],
  [9999, 0x3151, 0x5029, "currentCompany.currentCompany", "万能驱", "ry5088_fq_vk99_3m_8k"],
  [2255, 0x3151, 0x502d, "AJAZZMOUSE", "AK680 MAX", "ry5088_sg9005_rt004_dm_hall_8k"],
  [2268, 0x3151, 0x502d, "AttackShark", "X65HE", "ry5088_sg9023_dm_8k_rt002"],
  [2270, 0x3151, 0x502d, "AttackShark", "X68HE", "ry5088_x68rt004_8k_dm"],
  [2301, 0x3151, 0x502d, "EWEADNV", "K68", "ry5088_k80_dm_8k_002"],
  [2304, 0x3151, 0x502d, "MonsGeek", "FUN60 PRO", "ry5088_akko_fun60pro_1m_8k"],
  [2310, 0x3151, 0x502d, "ZENITHPROSoftware", "ZENITH PRO", "ry5088_sg_sg8948_1m_8k_v300"],
  [2326, 0x3151, 0x502d, "XinMengK65Keyboard", "Beat65-keyboard", "ry5088_k65rt002_dm_hall_8k"],
  [2335, 0x3151, 0x502d, "Mambasnake", "M82HE", "ry5088_sg_sg9015_1m_8k"],
  [2348, 0x3151, 0x502d, "EWEADNV", "ZAP68", "ry5088_battle68pro_dm_8k_hall_002"],
  [2381, 0x3151, 0x502d, "MonsGeek", "FUN60 Ultra", "ry5088_fun60ultra_8k_dm"],
  [2386, 0x3151, 0x502d, "rongyuan", "X107", "ry5088_fq_x107_1m_8k"],
  [2446, 0x3151, 0x502d, "Syntech", "Chronos 68", "ry5088_hc68_8k_dm_002"],
  [2450, 0x3151, 0x502d, "Skyloong", "GK75", "ry5088_gk75_dm_8k_002"],
  [2464, 0x3151, 0x502d, "MonsGeek", "FUN60 PRO", "ry5088_fun60pro_8k_dm"],
  [2472, 0x3151, 0x502d, "AttackShark", "X68HE", "ry5088_x682_8k_dm"],
  [2485, 0x3151, 0x502d, "ROYALAXE", "X68", "ry5088_yx_k80_x68_dm_8k_hall_002"],
  [2499, 0x3151, 0x502d, "PIIFOXDRIVER", "DEFENDER 68", "ry5088_kf109_defender68_1m_8k"],
  [2507, 0x3151, 0x502d, "Skyloong", "GK75", "ry5088_gk75_dm_8k_002_nolight"],
  [2535, 0x3151, 0x502d, "XinMengK65Keyboard", "Beat65-keyboard", "ry5088_beat652_8k_dm_002"],
  [2546, 0x3151, 0x502d, "MICROPACK", "K-68M", "ry5088_k80a_dm_8k_002"],
  [2550, 0x3151, 0x502d, "EPOMAKER", "Epomaker M65", "ry5088_mmdkm60c_dm_8k_002"],
  [2552, 0x3151, 0x502d, "AttackShark", "K85", "ry5088_sg_sg8948g_1m_8k"],
  [2572, 0x3151, 0x502d, "gamakay2", "NS68", "ry5088_yx_k80_ns68_1m_8k_rt002"],
  [2586, 0x3151, 0x502d, "EPOMAKER", "KIIBOOM-68C", "ry5088_kiiboom68c_dm_8k"],
  [2589, 0x3151, 0x502d, "XinMengK65Keyboard", "Beat68-keyboard", "ry5088_zdm_xm_beat68_1m_8k"],
  [2621, 0x3151, 0x502d, "AJAZZMOUSE", "ALUX60", "ry5088_sg9040_dm_8k_002"],
  [2622, 0x3151, 0x502d, "AJAZZMOUSE", "ALUX60", "ry5088_sg9040_dm_8k_002_nolight"],
  [2648, 0x3151, 0x502d, "MonsGeek", "FUN75", "ry5088_mgk_fun75_8k_dm"],
  [2660, 0x3151, 0x502d, "AttackShark", "X87Ultra", "ry5088_sg9035_8k_1k_soc"],
  [2755, 0x3151, 0x502d, "AttackShark", "X68MAX", "ry5088_sg9041_dm_8k"],
  [2780, 0x3151, 0x502d, "sunsonny", "N-J100", "ry5088_sg8948j_dm_8k_002"],
  [2782, 0x3151, 0x502d, "akko", "TAC75 HE", "ry5088_akko_tac75he_8k_dm"],
  [2796, 0x3151, 0x502d, "WINSTAR", "RK-X44-67", "ry5088_sg9023b_dm_8k_002"],
  [2797, 0x3151, 0x502d, "XinMengK65Keyboard", "Beat75", "ry5088_zdm_beat75v2_8k_dm"],
  [2810, 0x3151, 0x502d, "AJAZZMOUSE", "NS67", "ry5088_sg9038_8k_dm"],
  [2828, 0x3151, 0x502d, "LOMZHUBWEB", "Lomz 75S", "ry5088_mk25032_8k_dm"],
  [2844, 0x3151, 0x502d, "AttackShark", "R82HE", "ry5088_zdm_r82_dm"],
  [2870, 0x3151, 0x502d, "EPOMAKER", "Epomaker 65", "ry5088_epomaker65_dm_8k"],
  [2902, 0x3151, 0x502d, "AttackShark", "X68HE", "ry5088_x68v2_8k_dm"],
  [2904, 0x3151, 0x502d, "VGNNEON", "Neon75", "ry5088_jc_gk8640g_1m_8k"],
  [2906, 0x3151, 0x502d, "EWEADNV", "DEEP80", "ry5088_fq_x110v2_b_deep80_1m_8k"],
  [2928, 0x3151, 0x502d, "蝴蝶", "B75", "ry5088_zdm_beat75v2_8k_dm"],
  [2930, 0x3151, 0x502d, "Gamepro", "MK160B MAX", "ry5088_sg_sg8948_1m_8k"],
  [3115, 0x3151, 0x502d, "rongyuan", "IROK ND_63", "ry5088_jc_gk8145g_1m_8k"],
  [3129, 0x3151, 0x502d, "akko", "5075S HE", "ry5088_akko_5075bv2he_1m"],
  [3334, 0x3151, 0x502d, "AttackShark", "K85", "ry5088_halljoy_k85"],
  [3650, 0x3151, 0x502d, "AttackShark", "R68HE", "ry5088_halljoy_r68he"],
  [2299, 0x3151, 0x502e, "MonsGeek", "FUN60", "ry5088_fun60_nolight_1k_005"],
  [2281, 0x3151, 0x502f, "蚂蚁电竞", "AGK75 U2", "ry5088_agk75u2_soc_8k_002"],
  [2305, 0x3151, 0x502f, "MonsGeek", "FUN60 PRO", "ry5088_fun60pro_8k_002"],
  [2308, 0x3151, 0x502f, "AttackShark", "X65PRO", "ry5088_sg9006_8k_002"],
  [2336, 0x3151, 0x502f, "AJAZZMOUSE", "AK680 MAX", "ry5088_sg9005_8k_8k_002"],
  [2343, 0x3151, 0x502f, "AJAZZMOUSE", "AK680 MAX", "ry5088_sg9005_8k_1k_002"],
  [2356, 0x3151, 0x502f, "AttackShark", "X82PRO HE", "ry5088_sg_sg9015_3m_8k"],
  [2368, 0x3151, 0x502f, "Mambasnake", "X60HE", "ry5088_mk666_soc_8k_002"],
  [2370, 0x3151, 0x502f, "AttackShark", "X68PRO HE", "ry5088_x68_8k_002"],
  [2371, 0x3151, 0x502f, "AJAZZMOUSE", "AK680 MAX", "ry5088_sg9005_ns68_002_8k_1k_nolight"],
  [2436, 0x3151, 0x502f, "XinMengK65Keyboard", "Beat65-keyboard", "ry5088_beat65_8k_1k_002"],
  [2520, 0x3151, 0x502f, "EPOMAKER", "HE75 Mag", "ry5088_x87a_he75mag_8k_8k_002"],
  [2576, 0x3151, 0x502f, "Keydous", "NJ98-CP", "ry5088_nj98cp_8k_8k_002"],
  [2590, 0x3151, 0x502f, "XinMengK65Keyboard", "Beat68-keyboard", "ry5088_zdm_xm_beat68_3m_8k_1k"],
  [2638, 0x3151, 0x502f, "gamakay2", "NS68", "ry5088_k80ns68_8k_1k_002"],
  [2680, 0x3151, 0x502f, "XinMengK65Keyboard", "Beat68-keyboard", "ry5088_zdm_xm_beat68_3m_8k_8k"],
  [2690, 0x3151, 0x502f, "rongyuan", "DK82 HE", "ry5088_osd_dk82_3m_8k_8k"],
  [2746, 0x3151, 0x502f, "AJAZZMOUSE", "NS67 PRO", "ry5088_sg9038_8k_8k"],
  [2752, 0x3151, 0x502f, "NyfterUG", "Nyf HE 82K", "ry5088_osd_dk82_uk_3m_8k_8k"],
  [2756, 0x3151, 0x502f, "AttackShark", "R75PROHE", "ry5088_sg8995_3m_8k_1k"],
  [2781, 0x3151, 0x502f, "VGNNEON", "Neon75", "ry5088_jc_gk6980gw_8k_8k"],
  [2798, 0x3151, 0x502f, "AttackShark", "R82PROHE", "ry5088_zdm_r82_8k_1k"],
  [2807, 0x3151, 0x502f, "akko", "5075B V2 HE", "ry5088_akko5075b_3m_8k_1k_1049es"],
  [2829, 0x3151, 0x502f, "akko", "5087B V2 HE", "ry5088_akko_5087b_3m_8k_1k"],
  [2839, 0x3151, 0x502f, "akko", "MOD007 V5 HE", "ry5088_akko_mod007_v5_3m_8k_8k"],
  [2859, 0x3151, 0x502f, "VGNNEON", "Neon75", "ry5088_jc_gk8640w_8k_8k"],
  [2892, 0x3151, 0x502f, "rongyuan", "Gaming Keyboard", "ry5088_x87a_dy_8k_8k_002"],
  [2901, 0x3151, 0x502f, "AttackShark", "X68PRO HE", "ry5088_x68v2_8k"],
  [2905, 0x3151, 0x502f, "VGNNEON", "Neon75", "ry5088_jc_gk8640w_ulter_3m_8k_8k"],
  [3064, 0x3151, 0x502f, "蚂蚁电竞", "AGK75 U2", "ry5088_mydj_agk75_u2_1m_pan1080_1K"],
  [2247, 0x3151, 0x5030, "MonsGeek", "M1 V5 TMR", "ry5088_m1w_v5_soc_8k"],
  [2306, 0x3151, 0x5030, "MonsGeek", "FUN60 MAX", "ry5088_fun60max_8k"],
  [2307, 0x3151, 0x5030, "MonsGeek", "FUN60 Ultra", "ry5088_fun60max2_8k"],
  [2387, 0x3151, 0x5030, "MonsGeek", "FUN60 Ultra", "ry5088_fun60ultra_8k_2049e"],
  [2398, 0x3151, 0x5030, "VKMS", "MAG75 Max", "ry5088_fq_x78_3m_8k_8k"],
  [2410, 0x3151, 0x5030, "VKMS", "VK99", "ry5088_fq_vk99_3m_8k"],
  [2426, 0x3151, 0x5030, "EWEADNV", "ZAP68", "ry5088_zap68_8k_1k_hall"],
  [2447, 0x3151, 0x5030, "腹灵", "NX68pro", "ry5088_k2413a_soc_hall_8k_8k"],
  [2453, 0x3151, 0x5030, "akko", "MOD007 V5 HE", "ry5088_mod007v5he_soc_8k_8k"],
  [2454, 0x3151, 0x5030, "Keydous", "NJ81-CP", "ry5088_nj81cp_8k_8k"],
  [2510, 0x3151, 0x5030, "EWEADNV", "ZAP68Ultra", "ry5088_zap68ultra_8k_8k_hall"],
  [2527, 0x3151, 0x5030, "EWEADNV", "ZAP87", "ry5088_zap87_8k_1k_002"],
  [2536, 0x3151, 0x5030, "MonsGeek", "M1 V5 TMR", "ry5088_akko_m1_v5_uk_3m_pan1080_8k"],
  [2574, 0x3151, 0x5030, "EWEADNV", "DEEP80", "ry5088_x110b_deep80_8k_1k"],
  [2581, 0x3151, 0x5030, "akko", "Mineral02", "ry5088_mjk_mineral02_8k_8k"],
  [2585, 0x3151, 0x5030, "MonsGeek", "M3 V5", "ry5088_akko_mjk_m3v5_8k_8k"],
  [2592, 0x3151, 0x5030, "AJAZZMOUSE", "ALUX68 PRO", "ry5088_shengkuan_sg9028_3m_hall_8k_8k_001"],
  [2593, 0x3151, 0x5030, "AJAZZMOUSE", "ALUX68 PRO", "ry5088_shengkuan_sg9028nolight_3m_8k_1k"],
  [2594, 0x3151, 0x5030, "FREEWOLF", "F68 PRO", "ry5088_zdm_zyl_free_wolf_f68_3m_8k_1k"],
  [2599, 0x3151, 0x5030, "AJAZZMOUSE", "ALUX68 PRO", "ry5088_shengkuan_sg9028variant_3m_8k_1k"],
  [2601, 0x3151, 0x5030, "MonsGeek", "M2 V5", "ry5088_akko_mjk_m2v5_8k_8k"],
  [2605, 0x3151, 0x5030, "AJAZZMOUSE", "AK680MC", "ry5088_ak680mcc_8k_8k"],
  [2609, 0x3151, 0x5030, "AJAZZMOUSE", "AK680MC", "ry5088_ak680mcd_8k_1k"],
  [2611, 0x3151, 0x5030, "rongyuan", "Gaming Keyboard", "ry5088_mk610_8k_dm"],
  [2618, 0x3151, 0x5030, "rongyuan", "GK06-61", "ry5088_gk06_8k_1k"],
  [2619, 0x3151, 0x5030, "akko", "Gem02", "ry5088_mjk_gem02_8k_8k"],
  [2624, 0x3151, 0x5030, "rongyuan", "YC100", "ry5088_yc100_8k_1k"],
  [2628, 0x3151, 0x5030, "GKX68MAGNUM", "GKX68", "ry5088_mk606_68k_dm_8k_uk"],
  [2633, 0x3151, 0x5030, "AttackShark", "Beat75", "ry5088_beat75_8k_1k"],
  [2634, 0x3151, 0x5030, "FREEWOLF", "F68", "ry5088_zdm_zyl_free_wolf_f68_1m_1k"],
  [2637, 0x3151, 0x5030, "EWEADNV", "SMART 875", "ry5088_smart875he_8k_8k"],
  [2642, 0x3151, 0x5030, "EPOMAKER", "G84 HE", "ry5088_fq_x122_rt001_3m_8k_8k"],
  [2650, 0x3151, 0x5030, "AttackShark", "X68Ultra", "ry5088_sg9041_soc_8k_1k"],
  [2652, 0x3151, 0x5030, "EWEADNV", "DEEP80", "ry5088_fq_x110a_3m_8k_8k"],
  [2669, 0x3151, 0x5030, "腹灵", "GP75HE", "ry5088_k242_8k_8k"],
  [2671, 0x3151, 0x5030, "XinMengK65Keyboard", "Beat68-keyboard", "ry5088_zdm_xm_beat68elite_8k_1k"],
  [2677, 0x3151, 0x5030, "MageGee", "Gaming Keyboard", "ry5088_nbd_mk902_3m_8k_1k"],
  [2679, 0x3151, 0x5030, "MonsGeek", "M1 V5 TMR", "ry5088_m1v5heb_soc_8k_dfn4"],
  [2683, 0x3151, 0x5030, "akko", "MOD007S V3-HE", "ry5088_mod007sv3he_dm_8k"],
  [2703, 0x3151, 0x5030, "腹灵", "MK870 HE", "ry5088_k258_8k_8k"],
  [2704, 0x3151, 0x5030, "akko", "MOD007S V3-HE UK", "ry5088_mod007sv3he_uk_8k_dm"],
  [2709, 0x3151, 0x5030, "gamakay2", "LK75", "ry5088_hf_kf810_3m_8k_1k"],
  [2710, 0x3151, 0x5030, "EWEADNV", "DEEP68", "ry5088_x111a_3m_8k_8k"],
  [2712, 0x3151, 0x5030, "MageGee", "MK25022", "ry5088_nbd_mk25022b_3m_8k_1k"],
  [2721, 0x3151, 0x5030, "MonsGeek", "Verve68", "ry5088_veekosk0038_8k_8k"],
  [2731, 0x3151, 0x5030, "XinMengK65Keyboard", "K982D", "ry5088_zmd_k982d_3m_1k"],
  [2740, 0x3151, 0x5030, "MageGee", "MK25020", "ry5088_nbd_mk25020_3m_8k_1k"],
  [2743, 0x3151, 0x5030, "akko", "RAY68", "ry5088_k0026_8k_1k"],
  [2761, 0x3151, 0x5030, "EPOMAKER", "HE68 Llte", "ry5088_hf_kf109_3m_8k_1k"],
  [2766, 0x3151, 0x5030, "rongyuan", "MK-23", "ry5088_sg9000_3m_8k_1k"],
  [2769, 0x3151, 0x5030, "AttackShark", "X85Ultra", "ry5088_zdm_zyl_x85ultra_8k_1k_3m"],
  [2770, 0x3151, 0x5030, "XinMengK65Keyboard", "Beat75", "ry5088_zdm_beat75v2_8k_8k_3m"],
  [2772, 0x3151, 0x5030, "rongyuan", "SG8992", "ry5088_sg8992_3m_8k_1k"],
  [2775, 0x3151, 0x5030, "MageGee", "Gaming Keyboard", "ry5088_nbd_mk25023_3m_8k_1k"],
  [2776, 0x3151, 0x5030, "rongyuan", "SG8905", "ry5088_sg8905_3m_8k_1k"],
  [2785, 0x3151, 0x5030, "MonsGeek", "FUN60 PRO", "ry5088_akko_fun60_3m_8k_1k"],
  [2789, 0x3151, 0x5030, "MageGee", "CAPTAIN87", "ry5088_nbd_mk25022jp_3m_8k_1k_1k"],
  [2792, 0x3151, 0x5030, "AttackShark", "X96HE", "ry5088_sg_sg9009_3m_8k_1k"],
  [2793, 0x3151, 0x5030, "AttackShark", "R86PROHE", "ry5088_sg8967_8k_1k"],
  [2795, 0x3151, 0x5030, "XinMengK65Keyboard", "K980", "ry5088_zdm_k980_8k_1k"],
  [2799, 0x3151, 0x5030, "EWEADNV", "SEEK75", "ry5088_qxz_seek82_8k_1k"],
  [2808, 0x3151, 0x5030, "gamakay2", "LK75", "ry5088_hf_kf810_ry1049es_8k_1k"],
  [2811, 0x3151, 0x5030, "MonsGeek", "FUN68", "ry5088_akko_fun68_8k_8k_3m"],
  [2819, 0x3151, 0x5030, "MonsGeek", "M1 V5 HE", "ry5088_akko_m1v5_3m_8k_8k"],
  [2832, 0x3151, 0x5030, "Veekos", "Shine60", "ry5088_shine60_8k_1k"],
  [2833, 0x3151, 0x5030, "AttackShark", "X68Ultra", "ry5088_sg9041_3m_8k_1k"],
  [2835, 0x3151, 0x5030, "EDRA", "EK368RT", "ry5088_sg9004_8k_1k"],
  [2845, 0x3151, 0x5030, "MonsGeek", "M2 V5 HE", "ry5088_akko_m2v5_3m_8k_8k"],
  [2852, 0x3151, 0x5030, "AttackShark", "X87Ultra", "ry5088_sg9035_3m_8k_1k"],
  [2865, 0x3151, 0x5030, "YUNZII", "RT75PRO", "ry5088_zmd_k982d_3m_8k_1k"],
  [2874, 0x3151, 0x5030, "MonsGeek", "M3 V5 HE", "ry5088_akko_m3v5_3m_8k_8k"],
  [2881, 0x3151, 0x5030, "akko", "K0039", "ry5088_k0039_8k_1k"],
  [2884, 0x3151, 0x5030, "EWEADNV", "SEEK75", "ry5088_qxz_seek82_8k_dm"],
  [2885, 0x3151, 0x5030, "akko", "Mineral02", "ry5088_mjk_mineral02_8k_8k"],
  [2887, 0x3151, 0x5030, "MageGee", "Gaming Keyboard", "ry5088_nbd_mk25023a_3m_8k_1k"],
  [2893, 0x3151, 0x5030, "Acrox", "KM9", "ry5088_sy857_3m_8k_1k"],
  [2903, 0x3151, 0x5030, "akko", "Mineral01", "ry5088_mjk_mineral01_8k_8k"],
  [2916, 0x3151, 0x5030, "SUNROSE", "JK82-1", "ry5088_bd_jk82_3m_8k_1k"],
  [2924, 0x3151, 0x5030, "akko", "RAY68", "ry5088_k0026_8k_dm"],
  [2935, 0x3151, 0x5030, "AttackShark", "X82PRO HE", "ry5088_halljoy_x82pro_he"],
  [2938, 0x3151, 0x5030, "AttackShark", "X65PRO", "ry5088_sg_sg9006_3m_8k_1k"],
  [2949, 0x3151, 0x5030, "MonsGeek", "M1 V5 TMR", "ry5088_akko_m1v5he_3m_8k_8k"],
  [2959, 0x3151, 0x5030, "EPOMAKER", "G84 HE", "ry5088_fq_x122_3m_8k_8k"],
  [2964, 0x3151, 0x5030, "AttackShark", "X96HE", "ry5088_sg_sg9009_1m_8k"],
  [2966, 0x3151, 0x5030, "rongyuan", "SG8992", "ry5088_sg8992_3m_8k_8k"],
  [2967, 0x3151, 0x5030, "Skyloong", "GK68", "ry5088_jz_gk68_3m_8k_8k"],
  [2968, 0x3151, 0x5030, "AttackShark", "R85Ultra", "ry5088_sg9047_3m_8k_8k"],
  [2972, 0x3151, 0x5030, "rongyuan", "SG8905", "ry5088_sg_yfk_sg8905_3m_8k_8k"],
  [2973, 0x3151, 0x5030, "ABKO", "NX108", "ry5088_fl_k2402_3m_8k_8k"],
  [2976, 0x3151, 0x5030, "rongyuan", "Beat75", "ry5088_zdm_beat75v2_lovely_8k"],
  [2978, 0x3151, 0x5030, "AttackShark", "K85PROHE", "ry5088_sg_sg8948_3m_8k_1k"],
  [2980, 0x3151, 0x5030, "rongyuan", "GM870Pro", "ry5088_xg985_8k_soc"],
  [2988, 0x3151, 0x5030, "腹灵", "X80HE", "ry5088_fl_k245_3m_8k_8k"],
  [2999, 0x3151, 0x5030, "Skyloong", "GK61", "ry5088_jz_gk61_3m_8k_8k"],
  [3002, 0x3151, 0x5030, "rongyuan", "FK51D2", "ry5088_afd_fk51D2_3m_8k_8k"],
  [3011, 0x3151, 0x5030, "EWEADNV", "ZAP87", "ry5088_zdm_zap87_3m_8k_1k"],
  [3012, 0x3151, 0x5030, "腹灵", "NX108", "ry5088_fl_k2402_3m_8k_8k"],
  [3025, 0x3151, 0x5030, "AJAZZMOUSE", "ALUX68 AIR", "ry5088_shengkuan_sg9028_3m_8k_8k_ry1049e"],
  [3036, 0x3151, 0x5030, "EWEADNV", "ZAP68", "ry5088_zdm_zap68_v2_3m_8k_1k"],
  [3040, 0x3151, 0x5030, "蝴蝶", "B98", "ry5088_zdm_k980_8k_1k"],
  [3054, 0x3151, 0x5030, "MageGee", "Gaming Keyboard", "ry5088_nbd_mk902b_3m_8k_1k"],
  [3055, 0x3151, 0x5030, "DARKFORCE", "Fib(68)", "ry5088_gbl_kb001_3m_8k_8k_v500h"],
  [3065, 0x3151, 0x5030, "AJAZZMOUSE", "NS87", "ry5088_sg_3m_8k_8k_ry1049es"],
  [3066, 0x3151, 0x5030, "rongyuan", "Gaming Keyboard", "ry5088_nbd_3m_8k_1k_ry1049es"],
  [3069, 0x3151, 0x5030, "rongyuan", "TK35", "ry5088_xg_3m_8k_1k_ry1049es"],
  [3070, 0x3151, 0x5030, "rongyuan", "TK35", "ry5088_xg_5_1m_8k_ry1049es"],
  [3076, 0x3151, 0x5030, "Ninjadog", "Varna Atlas", "ry5088_ty_vn66_3m_8k_1k"],
  [3086, 0x3151, 0x5030, "AttackShark", "X82HE", "ry5088_sg_1m_8k_ry1049es"],
  [3100, 0x3151, 0x5030, "YUNZII", "RT75 PRO", "ry5088_nopita_mk825_3m_8k"],
  [3106, 0x3151, 0x5030, "JINGSU", "KA67", "ry5088_saishun_ka67_3m_8k"],
  [3108, 0x3151, 0x5030, "GAMEPOWER", "TIRUS HE80", "ry5088_mk231v2_uk_8k_dm"],
  [3112, 0x3151, 0x5030, "AJAZZMOUSE", "NS87", "ry5088_sg9061_8k_soc"],
  [3221, 0x3151, 0x5030, "AttackShark", "X820pro", "ry5088_halljoy_x820pro"],
  [3299, 0x3151, 0x5030, "MonsGeek", "FUN60 MAX", "ry5088_akko_fun60max_3m_8k"],
  [3460, 0x3151, 0x5030, "MonsGeek", "Verve68T", "ry5088_akko_k0038b_3m_8k_8k"],
  [3737, 0x3151, 0x5030, "AttackShark", "R98ULTRA", "ry5088_halljoy_r98ultra"],
  [3748, 0x3151, 0x5030, "AttackShark", "R98GT", "ry5088_halljoy_r98gt"],
  [2342, 0x3151, 0x5033, "rongyuan", "FF101", "ry5088_hc_ff101_machine"],
  [2727, 0x3151, 0x5033, "GVSTONE", "GV10M-8K", "ry5088_hc_gv10m_3m_8k"],
  [2801, 0x3151, 0x5033, "GVSTONE", "GV8M-8K", "ry5088_gv8m_8k_machine"],
  [2820, 0x3151, 0x5033, "GKX68MAGNUM", "Gaming Keyboard", "ry5088_mk806b_8k_machine"],
  [2234, 0x374a, 0xa213, "VKMS", "VK MAG75 Lite", "ry5088_x78rt004_mag75_8k_dm"],
  [2227, 0x374a, 0xa216, "VKMS", "VK MAG75 Pro", "ry5088_x78rt001_mag75_8k_dm"],
  [2246, 0x374a, 0xa216, "VKMS", "VK MAG 75", "ry5088_x78rt001_mag75_8k_dm"],
  [2831, 0x374a, 0xa219, "VKMS", "VK99 Gaming", "ry5088_fq_vk99_8k_8k"],
  [2320, 0x374a, 0xa225, "VKMS", "VK MAG68", "ry5088_x118mag68_dm_8k_002"],
  [2560, 0x374a, 0xa228, "VKMS", "NB68", "ry5088_fq_ns68_3m_8k_8k_rt002"],
  [2757, 0x374a, 0xa236, "VKMS", "NB68 Max", "ry5088_fq_x82vk_nb68max_3m_8k_8k"],
  [3111, 0x374a, 0xa236, "VKMS", "NB68 Max", "ry5088_0001_fq_x82_vk_nb68_max_3m_8k_8k"],
  [2791, 0x379a, 0x1803, "Hator", "GEO65HE", "ry5088_k2404_uk_3m_8k_8k"],
  [2800, 0x379a, 0x1803, "Hator", "HTK3880UA", "ry5088_k2505_8k_8k"],
  [2806, 0x379a, 0x1803, "Hator", "K2405", "ry5088_k2405_uk_3m_8k_8k"],
  [2853, 0x379a, 0x1803, "Hator", "HTK1880UA", "ry5088_k2505he_ua_1m_8k"],
  [2856, 0x379a, 0x1803, "Hator", "HTK1880", "ry5088_k2505he_ua_1m_8k"],
  [2857, 0x379a, 0x1803, "Hator", "HTK3880", "ry5088_k2505_8k_8k"],
  [2858, 0x379a, 0x1803, "Hator", "HTK3880EU", "ry5088_k2505hee_8k_uk"],
  [2876, 0x379a, 0x1803, "Hator", "HTK3860UA", "ry5088_k2506he_c_3m_8k_8k"],
  [2917, 0x379a, 0x1803, "Hator", "HTK1860UA", "ry5088_k2506he_a_ua_8k_dm"],
  [2918, 0x379a, 0x1803, "Hator", "HTK1860", "ry5088_k2506he_b_us_8k_dm"],
  [2919, 0x379a, 0x1803, "Hator", "HTK3860", "ry5088_k2506he_c_3m_8k_8k"],
  [2920, 0x379a, 0x1803, "Hator", "HTK3860EU", "ry5088_k2506hee_uk_3m_8k_8k"],
  [3269, 0x38ee, 0x0001, "MonsGeek", "Shine68", "ry5088_akko_veekosshine68_3m_8k"],
  [3270, 0x38ee, 0x0009, "MonsGeek", "Shine68", "ry5088_akko_veekosshine68_1m_8k"],
  [3429, 0x38ee, 0x0009, "MonsGeek", "FUN68 ISO", "ry5088_fun68_uk_dm_8k"],
];

export const RONGYUAN_DEVICE_CATALOG: readonly RongyuanDeviceRecord[] = RAW_DEVICE_CATALOG.map(
  ([devId, vendorId, productId, company, displayName, internalName]) => ({
    devId,
    vendorId,
    productId,
    company,
    brand: normalizeRongyuanBrand(company),
    displayName,
    internalName,
  }),
);

const DEVICE_BY_ID = new Map<number, RongyuanDeviceRecord>(
  RONGYUAN_DEVICE_CATALOG.map((entry) => [entry.devId, entry]),
);

const PIDS_BY_KEY = new Map<string, RongyuanPidEntry>(
  RONGYUAN_KNOWN_PIDS.map((entry) => [`${entry.vendorId}:${entry.productId}`, entry]),
);

export function lookupRongyuanDeviceById(devId: number): RongyuanDeviceRecord | null {
  return DEVICE_BY_ID.get(devId) ?? null;
}

export function lookupRongyuanPid(vendorId: number, productId: number): RongyuanPidEntry | null {
  return PIDS_BY_KEY.get(`${vendorId}:${productId}`) ?? null;
}

export function isRongyuanCandidatePid(vendorId: number, productId: number): boolean {
  if (vendorId === RONGYUAN_VENDOR_ID && RONGYUAN_EXCLUDED_PIDS.has(productId)) {
    return false;
  }
  return PIDS_BY_KEY.has(`${vendorId}:${productId}`);
}

export const RONGYUAN_HID_FILTERS: HIDDeviceFilter[] = RONGYUAN_KNOWN_PIDS.map((entry) => ({
  vendorId: entry.vendorId,
  productId: entry.productId,
  usagePage: RONGYUAN_CONFIG_USAGE_PAGE,
  usage: RONGYUAN_CONFIG_USAGE,
}));
