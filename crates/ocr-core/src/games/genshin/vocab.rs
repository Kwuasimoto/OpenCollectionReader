//! Closed vocabulary: everything the panel can say, mapped to GOOD keys.
//!
//! Set and character keys are copied verbatim from Genshin Optimizer
//! (`libs/gi/consts/src/{artifact,character}.ts`, fetched 2026-08-28).
//! Matching normalizes both sides to lowercase alphanumerics, so the display
//! name "Emblem of Severed Fate" and the key `EmblemOfSeveredFate` compare
//! equal without a separate display-name table. Jaro-Winkler handles OCR
//! misreads like "Xiangting".

use strsim::jaro_winkler;

const THRESHOLD: f64 = 0.85;

pub const SET_KEYS: &[&str] = &[
    "ADayCarvedFromRisingWinds",
    "Adventurer",
    "ArchaicPetra",
    "AubadeOfMorningstarAndMoon",
    "Berserker",
    "BlizzardStrayer",
    "BloodstainedChivalry",
    "BraveHeart",
    "CelestialGift",
    "CrimsonWitchOfFlames",
    "DeepwoodMemories",
    "DefendersWill",
    "DesertPavilionChronicle",
    "DisenchantmentInDeepShadow",
    "EchoesOfAnOffering",
    "EmblemOfSeveredFate",
    "FinaleOfTheDeepGalleries",
    "FlowerOfParadiseLost",
    "FragmentOfHarmonicWhimsy",
    "Gambler",
    "GildedDreams",
    "GladiatorsFinale",
    "GoldenTroupe",
    "HeartOfDepth",
    "HeartOfTheFurnace",
    "HuskOfOpulentDreams",
    "Instructor",
    "Lavawalker",
    "LongNightsOath",
    "LuckyDog",
    "MaidenBeloved",
    "MarechausseeHunter",
    "MartialArtist",
    "NightOfTheSkysUnveiling",
    "NighttimeWhispersInTheEchoingWoods",
    "NoblesseOblige",
    "NymphsDream",
    "ObsidianCodex",
    "OceanHuedClam",
    "PaleFlame",
    "PrayersForDestiny",
    "PrayersForIllumination",
    "PrayersForWisdom",
    "PrayersToSpringtime",
    "ResolutionOfSojourner",
    "RetracingBolide",
    "ScarletProof",
    "Scholar",
    "ScrollOfTheHeroOfCinderCity",
    "ShimenawasReminiscence",
    "SilkenMoonsSerenade",
    "SongOfDaysPast",
    "TenacityOfTheMillelith",
    "TheExile",
    "ThunderingFury",
    "Thundersoother",
    "TinyMiracle",
    "TravelingDoctor",
    "UnfinishedReverie",
    "VermillionHereafter",
    "ViridescentVenerer",
    "VourukashasGlow",
    "WanderersTroupe",
];

/// Non-traveler characters. The Traveler's in-game name is player-chosen,
/// so an equipped name that snaps to nothing is attributed to `"Traveler"`
/// (GOOD's location key for them) by the parser.
pub const CHARACTER_KEYS: &[&str] = &[
    "Aino",
    "Albedo",
    "Alhaitham",
    "Aloy",
    "Alyosha",
    "Amber",
    "AratakiItto",
    "Arlecchino",
    "Baizhu",
    "Barbara",
    "Beidou",
    "Bennett",
    "Candace",
    "Charlotte",
    "Chasca",
    "Chevreuse",
    "Chiori",
    "Chongyun",
    "Citlali",
    "Clorinde",
    "Collei",
    "Columbina",
    "Cyno",
    "Dahlia",
    "Dehya",
    "Diluc",
    "Diona",
    "Dori",
    "Durin",
    "Emilie",
    "Escoffier",
    "Eula",
    "Faruzan",
    "Fischl",
    "Flins",
    "Freminet",
    "Furina",
    "Gaming",
    "Ganyu",
    "Gorou",
    "HuTao",
    "Iansan",
    "Illuga",
    "Ifa",
    "Ineffa",
    "Jahoda",
    "Jean",
    "Kachina",
    "KaedeharaKazuha",
    "Kaeya",
    "KamisatoAyaka",
    "KamisatoAyato",
    "Kaveh",
    "Keqing",
    "Kinich",
    "Kirara",
    "Klee",
    "KujouSara",
    "KukiShinobu",
    "LanYan",
    "Lauma",
    "Layla",
    "Linnea",
    "Lisa",
    "Lohen",
    "Lynette",
    "Lyney",
    "Mavuika",
    "Mika",
    "Mona",
    "Mualani",
    "Nahida",
    "Navia",
    "Nefer",
    "Neuvillette",
    "Nicole",
    "Nilou",
    "Ningguang",
    "Noelle",
    "Odette",
    "Ororon",
    "Prune",
    "Qiqi",
    "RaidenShogun",
    "Razor",
    "Rosaria",
    "Sandrone",
    "SangonomiyaKokomi",
    "Sayu",
    "Sethos",
    "Shenhe",
    "ShikanoinHeizou",
    "Sigewinne",
    "Skirk",
    "Somnia",
    "Sucrose",
    "Tartaglia",
    "Thoma",
    "Tighnari",
    "Varesa",
    "Varka",
    "Venti",
    "Wanderer",
    "Wriothesley",
    "Xiangling",
    "Xianyun",
    "Xiao",
    "Xilonen",
    "Xingqiu",
    "Xinyan",
    "YaeMiko",
    "Yanfei",
    "Yaoyao",
    "Yelan",
    "Yoimiya",
    "YumemizukiMizuki",
    "YunJin",
    "Zhongli",
    "Zibai",
];

/// (display name, GOOD key)
pub const SLOTS: &[(&str, &str)] = &[
    ("Flower of Life", "flower"),
    ("Plume of Death", "plume"),
    ("Sands of Eon", "sands"),
    ("Goblet of Eonothem", "goblet"),
    ("Circlet of Logos", "circlet"),
];

/// (display name, GOOD key). Percent variants of HP/ATK/DEF (`hp_`, …) are
/// derived by the parser from the presence of a `%` in the value.
pub const STATS: &[(&str, &str)] = &[
    ("HP", "hp"),
    ("ATK", "atk"),
    ("DEF", "def"),
    ("Elemental Mastery", "eleMas"),
    ("Energy Recharge", "enerRech_"),
    ("Healing Bonus", "heal_"),
    ("CRIT Rate", "critRate_"),
    ("CRIT DMG", "critDMG_"),
    ("Physical DMG Bonus", "physical_dmg_"),
    ("Anemo DMG Bonus", "anemo_dmg_"),
    ("Geo DMG Bonus", "geo_dmg_"),
    ("Electro DMG Bonus", "electro_dmg_"),
    ("Hydro DMG Bonus", "hydro_dmg_"),
    ("Pyro DMG Bonus", "pyro_dmg_"),
    ("Cryo DMG Bonus", "cryo_dmg_"),
    ("Dendro DMG Bonus", "dendro_dmg_"),
];

/// Lowercase alphanumerics only: `"Gladiator's Finale"` → `"gladiatorsfinale"`.
pub fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Best candidate for `text`: an exact normalized match wins outright;
/// otherwise the highest Jaro-Winkler score at or above [`THRESHOLD`].
fn snap<'a>(text: &str, candidates: impl Iterator<Item = (&'a str, &'a str)>) -> Option<&'a str> {
    let needle = normalize(text);
    if needle.is_empty() {
        return None;
    }
    let mut best: Option<(f64, &'a str)> = None;
    for (display, key) in candidates {
        let hay = normalize(display);
        if hay == needle {
            return Some(key);
        }
        let score = jaro_winkler(&needle, &hay);
        if score >= THRESHOLD && best.is_none_or(|(s, _)| score > s) {
            best = Some((score, key));
        }
    }
    best.map(|(_, key)| key)
}

pub fn snap_set(text: &str) -> Option<&'static str> {
    snap(text, SET_KEYS.iter().map(|k| (*k, *k)))
}

pub fn snap_character(text: &str) -> Option<&'static str> {
    snap(text, CHARACTER_KEYS.iter().map(|k| (*k, *k)))
}

pub fn snap_slot(text: &str) -> Option<&'static str> {
    snap(text, SLOTS.iter().copied())
}

pub fn snap_stat(text: &str) -> Option<&'static str> {
    snap(text, STATS.iter().copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_after_normalize() {
        assert_eq!(snap_set("Emblem of Severed Fate:"), Some("EmblemOfSeveredFate"));
        assert_eq!(snap_set("Gladiator's Finale"), Some("GladiatorsFinale"));
        assert_eq!(snap_set("Ocean-Hued Clam"), Some("OceanHuedClam"));
        assert_eq!(snap_character("Kamisato Ayaka"), Some("KamisatoAyaka"));
        assert_eq!(snap_slot("Sands of Eon"), Some("sands"));
    }

    #[test]
    fn ocr_typo_snaps() {
        assert_eq!(snap_character("Xiangting"), Some("Xiangling"));
        assert_eq!(snap_set("Emblen of Severed Fatc"), Some("EmblemOfSeveredFate"));
        assert_eq!(snap_stat("CRIT Rare"), Some("critRate_"));
    }

    #[test]
    fn unrelated_text_is_none() {
        assert_eq!(snap_set("Press to use Lock Assistance"), None);
        assert_eq!(snap_character(""), None);
        assert_eq!(snap_slot("Storm Cage"), None);
    }

    #[test]
    fn stat_display_maps_to_key() {
        assert_eq!(snap_stat("Hp"), Some("hp"));
        assert_eq!(snap_stat("ATK"), Some("atk"));
        assert_eq!(snap_stat("Energy Recharge"), Some("enerRech_"));
        assert_eq!(snap_stat("CRIT DMG"), Some("critDMG_"));
        assert_eq!(snap_stat("Pyro DMG Bonus"), Some("pyro_dmg_"));
    }
}
