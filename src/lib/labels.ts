/** GOOD keys → what the game shows. */

const STAT_LABELS: Record<string, string> = {
  hp: "HP",
  hp_: "HP",
  atk: "ATK",
  atk_: "ATK",
  def: "DEF",
  def_: "DEF",
  eleMas: "Elemental Mastery",
  enerRech_: "Energy Recharge",
  heal_: "Healing Bonus",
  critRate_: "CRIT Rate",
  critDMG_: "CRIT DMG",
  physical_dmg_: "Physical DMG Bonus",
  anemo_dmg_: "Anemo DMG Bonus",
  geo_dmg_: "Geo DMG Bonus",
  electro_dmg_: "Electro DMG Bonus",
  hydro_dmg_: "Hydro DMG Bonus",
  pyro_dmg_: "Pyro DMG Bonus",
  cryo_dmg_: "Cryo DMG Bonus",
  dendro_dmg_: "Dendro DMG Bonus",
};

const SLOT_LABELS: Record<string, string> = {
  flower: "Flower",
  plume: "Plume",
  sands: "Sands",
  goblet: "Goblet",
  circlet: "Circlet",
};

export const statLabel = (key: string): string => STAT_LABELS[key] ?? key;
export const slotLabel = (key: string): string => SLOT_LABELS[key] ?? key;

/** Percent stats carry a trailing underscore in GOOD. */
export const formatValue = (key: string, value: number): string =>
  key.endsWith("_") ? `${value.toFixed(1)}%` : `${Math.round(value)}`;

/** `"EmblemOfSeveredFate"` → `"Emblem Of Severed Fate"`, `"HuTao"` → `"Hu Tao"`. */
export const spaced = (key: string): string => key.replace(/([a-z])([A-Z])/g, "$1 $2");

/** Level cap per ascension phase — badges and screens show `level/cap`. */
export const LEVEL_CAPS = [20, 40, 50, 60, 70, 80, 90];

/** Rarity → colour class (5 gold, 4 purple, 3 blue). */
export const RARITY_COLOR: Record<number, string> = { 5: "text-rarity-5", 4: "text-rarity-4", 3: "text-rarity-3" };

/** Slot marker glyphs (monochrome text presentation). */
export const SLOT_GLYPHS: Record<string, string> = {
  flower: "✿",
  plume: "❧",
  sands: "⧗",
  goblet: "⚗︎",
  circlet: "♛",
};
