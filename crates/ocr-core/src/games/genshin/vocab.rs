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

/// Weapon keys from Genshin Optimizer (`libs/gi/consts/src/weapon.ts`,
/// fetched 2026-08-28), grouped by type. Display names normalize to these
/// keys the same way set names do (`Wolf's Gravestone` → `WolfsGravestone`).
pub const WEAPON_KEYS: &[(&str, &str)] = &[
    // Sword (56)
    ("sword", "Absolution"),
    ("sword", "AmenomaKageuchi"),
    ("sword", "AquilaFavonia"),
    ("sword", "AthameArtis"),
    ("sword", "Azurelight"),
    ("sword", "BlackcliffLongsword"),
    ("sword", "CalamityOfEshu"),
    ("sword", "CinnabarSpindle"),
    ("sword", "CoolSteel"),
    ("sword", "DarkIronSword"),
    ("sword", "DullBlade"),
    ("sword", "Emberwell"),
    ("sword", "ExaiphanesBlade"),
    ("sword", "FavoniusSword"),
    ("sword", "FesteringDesire"),
    ("sword", "FilletBlade"),
    ("sword", "FinaleOfTheDeep"),
    ("sword", "FleuveCendreFerryman"),
    ("sword", "FluteOfEzpitzal"),
    ("sword", "FreedomSworn"),
    ("sword", "HaranGeppakuFutsu"),
    ("sword", "HarbingerOfDawn"),
    ("sword", "HereticsMoltenBlade"),
    ("sword", "IronSting"),
    ("sword", "KagotsurubeIsshin"),
    ("sword", "KeyOfKhajNisut"),
    ("sword", "LightbearingMoonshard"),
    ("sword", "LightOfFoliarIncision"),
    ("sword", "LionsRoar"),
    ("sword", "MistsplitterReforged"),
    ("sword", "MoonweaversDawn"),
    ("sword", "PeakPatrolSong"),
    ("sword", "PrimordialJadeCutter"),
    ("sword", "PrototypeRancour"),
    ("sword", "RoyalLongsword"),
    ("sword", "SacrificialSword"),
    ("sword", "SapwoodBlade"),
    ("sword", "SerenitysCall"),
    ("sword", "SilverSword"),
    ("sword", "SkyriderSword"),
    ("sword", "SkywardBlade"),
    ("sword", "SplendorOfTranquilWaters"),
    ("sword", "SturdyBone"),
    ("sword", "SummitShaper"),
    ("sword", "SwordOfDescension"),
    ("sword", "SwordOfNarzissenkreuz"),
    ("sword", "TheAlleyFlash"),
    ("sword", "TheBlackSword"),
    ("sword", "TheDockhandsAssistant"),
    ("sword", "TheFlute"),
    ("sword", "ToukabouShigure"),
    ("sword", "TravelersHandySword"),
    ("sword", "UrakuMisugiri"),
    ("sword", "WhitelakeFrostfeather"),
    ("sword", "WolfFang"),
    ("sword", "XiphosMoonlight"),
    // Claymore (45)
    ("claymore", "Akuoumaru"),
    ("claymore", "ATeaspoonOfTranscendence"),
    ("claymore", "AThousandBlazingSuns"),
    ("claymore", "BeaconOfTheReedSea"),
    ("claymore", "BlackcliffSlasher"),
    ("claymore", "BladeOfAtonement"),
    ("claymore", "BloodtaintedGreatsword"),
    ("claymore", "DebateClub"),
    ("claymore", "EarthShaker"),
    ("claymore", "FangOfTheMountainKing"),
    ("claymore", "FavoniusGreatsword"),
    ("claymore", "FerrousShadow"),
    ("claymore", "FlameForgedInsight"),
    ("claymore", "ForestRegalia"),
    ("claymore", "ForgedByTheGoldenMelody"),
    ("claymore", "FruitfulHook"),
    ("claymore", "GestOfTheMightyWolf"),
    ("claymore", "KatsuragikiriNagamasa"),
    ("claymore", "LithicBlade"),
    ("claymore", "LuxuriousSeaLord"),
    ("claymore", "MailedFlower"),
    ("claymore", "MakhairaAquamarine"),
    ("claymore", "MasterKey"),
    ("claymore", "OldMercsPal"),
    ("claymore", "PortablePowerSaw"),
    ("claymore", "PrototypeArchaic"),
    ("claymore", "Rainslasher"),
    ("claymore", "RedhornStonethresher"),
    ("claymore", "RoyalGreatsword"),
    ("claymore", "SacrificialGreatsword"),
    ("claymore", "SerpentSpine"),
    ("claymore", "SkyriderGreatsword"),
    ("claymore", "SkywardPride"),
    ("claymore", "SnowTombedStarsilver"),
    ("claymore", "SongOfBrokenPines"),
    ("claymore", "TalkingStick"),
    ("claymore", "TheBell"),
    ("claymore", "TheUnforged"),
    ("claymore", "TidalShadow"),
    ("claymore", "UltimateOverlordsMegaMagicSword"),
    ("claymore", "Verdict"),
    ("claymore", "WasterGreatsword"),
    ("claymore", "Whiteblind"),
    ("claymore", "WhiteIronGreatsword"),
    ("claymore", "WolfsGravestone"),
    // Polearm (43)
    ("polearm", "BalladOfTheFjords"),
    ("polearm", "BeginnersProtector"),
    ("polearm", "BlackcliffPole"),
    ("polearm", "BlackTassel"),
    ("polearm", "BloodsoakedRuins"),
    ("polearm", "CalamityQueller"),
    ("polearm", "CrescentPike"),
    ("polearm", "CrimsonMoonsSemblance"),
    ("polearm", "Deathmatch"),
    ("polearm", "DialoguesOfTheDesertSages"),
    ("polearm", "DisasterAndRemorse"),
    ("polearm", "DragonsBane"),
    ("polearm", "DragonspineSpear"),
    ("polearm", "EngulfingLightning"),
    ("polearm", "FavoniusLance"),
    ("polearm", "FootprintOfTheRainbow"),
    ("polearm", "FracturedHalo"),
    ("polearm", "Frostbreath"),
    ("polearm", "Halberd"),
    ("polearm", "IronPoint"),
    ("polearm", "KitainCrossSpear"),
    ("polearm", "LithicSpear"),
    ("polearm", "LumidouceElegy"),
    ("polearm", "MissiveWindspear"),
    ("polearm", "Moonpiercer"),
    ("polearm", "MountainBracingBolt"),
    ("polearm", "PrimordialJadeWingedSpear"),
    ("polearm", "ProspectorsDrill"),
    ("polearm", "ProspectorsShovel"),
    ("polearm", "PrototypeStarglitter"),
    ("polearm", "RightfulReward"),
    ("polearm", "RoyalSpear"),
    ("polearm", "SacrificersStaff"),
    ("polearm", "SkywardSpine"),
    ("polearm", "SongOfTheVigil"),
    ("polearm", "StaffOfHoma"),
    ("polearm", "StaffOfTheScarletSands"),
    ("polearm", "SymphonistOfScents"),
    ("polearm", "TamayurateiNoOhanashi"),
    ("polearm", "TheCatch"),
    ("polearm", "VortexVanquisher"),
    ("polearm", "WavebreakersFin"),
    ("polearm", "WhiteTassel"),
    // Bow (49)
    ("bow", "AlleyHunter"),
    ("bow", "AmosBow"),
    ("bow", "AquaSimulacra"),
    ("bow", "AstralVulturesCrimsonPlumage"),
    ("bow", "BlackcliffWarbow"),
    ("bow", "ChainBreaker"),
    ("bow", "Cloudforged"),
    ("bow", "CompoundBow"),
    ("bow", "CovenantOfFrostAndSnow"),
    ("bow", "ElegyForTheEnd"),
    ("bow", "EndOfTheLine"),
    ("bow", "FadingTwilight"),
    ("bow", "FavoniusWarbow"),
    ("bow", "FlowerWreathedFeathers"),
    ("bow", "GoldenFrostboundOath"),
    ("bow", "Hamayumi"),
    ("bow", "HuntersBow"),
    ("bow", "HuntersPath"),
    ("bow", "IbisPiercer"),
    ("bow", "JadeVista"),
    ("bow", "KingsSquire"),
    ("bow", "Messenger"),
    ("bow", "MitternachtsWaltz"),
    ("bow", "MouunsMoon"),
    ("bow", "PolarStar"),
    ("bow", "Predator"),
    ("bow", "PrototypeCrescent"),
    ("bow", "RainbowSerpentsRainBow"),
    ("bow", "RangeGauge"),
    ("bow", "RavenBow"),
    ("bow", "RecurveBow"),
    ("bow", "RoyalBow"),
    ("bow", "Rust"),
    ("bow", "SacrificialBow"),
    ("bow", "ScionOfTheBlazingSun"),
    ("bow", "SeasonedHuntersBow"),
    ("bow", "SequenceOfSolitude"),
    ("bow", "SharpshootersOath"),
    ("bow", "SilvershowerHeartstrings"),
    ("bow", "SkywardHarp"),
    ("bow", "Slingshot"),
    ("bow", "SnareHook"),
    ("bow", "SongOfStillness"),
    ("bow", "TheDaybreakChronicles"),
    ("bow", "TheFirstGreatMagic"),
    ("bow", "TheStringless"),
    ("bow", "TheViridescentHunt"),
    ("bow", "ThunderingPulse"),
    ("bow", "WindblumeOde"),
    // Catalyst (54)
    ("catalyst", "AngelosHeptades"),
    ("catalyst", "ApprenticesNotes"),
    ("catalyst", "AshGravenDrinkingHorn"),
    ("catalyst", "AThousandFloatingDreams"),
    ("catalyst", "BalladOfTheBoundlessBlue"),
    ("catalyst", "BlackcliffAgate"),
    ("catalyst", "BlackmarrowLantern"),
    ("catalyst", "CashflowSupervision"),
    ("catalyst", "ClashOfKings"),
    ("catalyst", "CranesEchoingCall"),
    ("catalyst", "DawningFrost"),
    ("catalyst", "DodocoTales"),
    ("catalyst", "EchoesOfTheHeart"),
    ("catalyst", "EmeraldOrb"),
    ("catalyst", "EtherlightSpindlelute"),
    ("catalyst", "EverlastingMoonglow"),
    ("catalyst", "EyeOfPerception"),
    ("catalyst", "FavoniusCodex"),
    ("catalyst", "FlowingPurity"),
    ("catalyst", "Frostbearer"),
    ("catalyst", "FruitOfFulfillment"),
    ("catalyst", "HakushinRing"),
    ("catalyst", "JadefallsSplendor"),
    ("catalyst", "KagurasVerity"),
    ("catalyst", "LostPrayerToTheSacredWinds"),
    ("catalyst", "MagicGuide"),
    ("catalyst", "MappaMare"),
    ("catalyst", "MemoryOfDust"),
    ("catalyst", "NightweaversLookingGlass"),
    ("catalyst", "NocturnesCurtainCall"),
    ("catalyst", "OathswornEye"),
    ("catalyst", "OtherworldlyStory"),
    ("catalyst", "PocketGrimoire"),
    ("catalyst", "PrototypeAmber"),
    ("catalyst", "QuantumCatalyst"),
    ("catalyst", "ReliquaryOfTruth"),
    ("catalyst", "RingOfYaxche"),
    ("catalyst", "RoyalGrimoire"),
    ("catalyst", "SacrificialFragments"),
    ("catalyst", "SacrificialJade"),
    ("catalyst", "SkywardAtlas"),
    ("catalyst", "SolarPearl"),
    ("catalyst", "StarcallersWatch"),
    ("catalyst", "SunnyMorningSleepIn"),
    ("catalyst", "SurfsUp"),
    ("catalyst", "TheWidsith"),
    ("catalyst", "ThrillingTalesOfDragonSlayers"),
    ("catalyst", "TomeOfTheEternalFlow"),
    ("catalyst", "TulaytullahsRemembrance"),
    ("catalyst", "TwinNephrite"),
    ("catalyst", "VividNotions"),
    ("catalyst", "WanderingEvenstar"),
    ("catalyst", "WaveridingWhirl"),
    ("catalyst", "WineAndSong"),
];

/// Weapon type line under the name, display → GOOD key.
pub const WEAPON_TYPES: &[(&str, &str)] = &[
    ("Sword", "sword"),
    ("Claymore", "claymore"),
    ("Polearm", "polearm"),
    ("Bow", "bow"),
    ("Catalyst", "catalyst"),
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

/// Weapon name → GOOD weapon key, and its type.
pub fn snap_weapon(text: &str) -> Option<(&'static str, &'static str)> {
    let key = snap(text, WEAPON_KEYS.iter().map(|(_, k)| (*k, *k)))?;
    WEAPON_KEYS.iter().find(|(_, k)| *k == key).map(|(t, k)| (*k, *t))
}

pub fn snap_weapon_type(text: &str) -> Option<&'static str> {
    snap(text, WEAPON_TYPES.iter().copied())
}

pub fn snap_element(text: &str) -> Option<&'static str> {
    snap(text, super::character::ELEMENTS.iter().map(|e| (*e, *e)))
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

    #[test]
    fn weapons_snap_from_display_names() {
        assert_eq!(snap_weapon("Wolf's Gravestone"), Some(("WolfsGravestone", "claymore")));
        assert_eq!(snap_weapon("Key of Khaj-Nisut"), Some(("KeyOfKhajNisut", "sword")));
        assert_eq!(snap_weapon("\"The Catch\""), Some(("TheCatch", "polearm")));
        assert_eq!(snap_weapon("A Thousand Floating Dreams"), Some(("AThousandFloatingDreams", "catalyst")));
        assert_eq!(snap_weapon("Amos' Bovv"), Some(("AmosBow", "bow")));
        assert_eq!(snap_weapon("Sands of Eon"), None);
        assert_eq!(snap_weapon_type("Polearm"), Some("polearm"));
        assert_eq!(snap_weapon_type("Circlet of Logos"), None);
    }
}
