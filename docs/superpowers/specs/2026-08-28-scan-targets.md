# Scan targets beyond artifacts (research, 2026-08-28)

What else Genshin Optimizer's GOOD import accepts, which in-game screens
carry that data, and what a scanning template for each would look like.
Sources: GO's GOOD docs and schema (`libs/gi/page-doc`, `libs/gi/schema`,
`libs/gi/consts` in frzyc/genshin-optimizer) and Inventory Kamera's scrapers
(Andrewthe13th/Inventory_Kamera — it drives the game with synthetic input,
which we will not do; its region choices and pitfalls still transfer).

## What GOOD accepts

```
IGOOD { format: "GOOD", version: 1|2|3, source, characters?, artifacts?, weapons?, materials? }

ICharacter { key: CharacterKey, level 1-100, constellation 0-6, ascension 0-6,
             talent { auto, skill, burst } }      // 1-15, WITHOUT constellation boosts
IWeapon    { key: WeaponKey, level 1-90, ascension 0-6, refinement 1-5,
             location: CharacterKey | "", lock }
IArtifact  { setKey, slotKey, level, rarity, mainStatKey, location, lock,
             substats: [{key, value}], unactivatedSubstats?: [{key, value}],
             totalRolls?, astralMark?, elixirCrafted? }
materials  { [MaterialKey]: count }               // GO itself barely uses this
```

Keys: 259 weapons (`TheCatch`, `KeyOfKhajNisut`, `SacrificersStaff` — PascalCase,
punctuation dropped), 5 weapon types (`sword claymore polearm bow catalyst`).
Characters: `location` uses `"Traveler"`; a character *entry* uses the elemental
form (`TravelerPyro`, ...). GO's schema clamps talents to the ascension's cap.

Two consequences for what we already ship:

1. **Traveler.** The Traveler's name is player-chosen, so it never snaps to the
   vocab. GOOD expects `"Traveler"` there, not `""`. Fixed: an equipped strip
   with an unknown name now yields `location: "Traveler"`; no strip = `""`.
2. **Unactivated substats.** GOOD v3 (backward compatible with v2) puts them
   in a separate `unactivatedSubstats` array. We emit `version: 2` with an
   `unactivated: true` flag inside `substats`, which GO ignores — so a greyed
   4th line imports as an *active* substat. Fix in the exporter only (labels
   and parser keep the flag): emit `version: 3`, serialize flagged substats
   into `unactivatedSubstats`, read both shapes back.

## Screens, best first

### 1. Bag → Weapons (detail panel) — cheapest, complete IWeapon

Same panel rectangle, same fonts, same lock glyph as artifacts. Header: name,
weapon type (`Sword` … in the slot line's place), stars. Body: `Base ATK 608`,
secondary stat (`CRIT DMG 66.2%`, absent on 1–2★), `Lv. 90/90`,
`Refinement Rank 1` (3★+ only), passive text, `Equipped: <name>`.

- level = left of `/`; ascension from the cap: 20→0 40→1 50→2 60→3 70→4 80→5 90→6
- refinement = digit after `Refinement Rank`, else 1
- name snaps to the 259-key weapon vocab (new glyphs to cover: `"` `-` `'`)
- validation like the main-stat table: Base ATK by (weapon, level, ascension)
  is a fixed curve in GO's data — a second cheap plausibility check

Template work: a `weapon` parse fn and regions on the existing profile; the
detector tells artifact from weapon by which vocab the second header line
snaps to (slot vs weapon type). Model: same font — retrain with weapon lines.

### 2. Character screen → Attributes — key, level, ascension

Top-left: character name (Inventory Kamera crops ~(128,15)–(458,83) at
1080p) with the element icon; `Lv. 80/90` top-right (~(1440,203)–(1688,245)).
Level and ascension exactly as for weapons. Element from the icon's colour
(pixel anchor) — needed only to pick the Traveler's elemental key.
Capture region is the whole screen, not the Bag panel: the profile grows a
second capture rectangle ("template") with its own anchors.

### 3. Character screen → Constellations — constellation count

Six nodes down the right edge. Unlocked nodes are lit, locked ones are dim
with a lock overlay. Inventory Kamera clicks each node and reads the
`Activate` button; we read the node colours at six fixed points instead
(no input). Needs one screenshot per state to calibrate the colours.

### 4. Character screen → Talents — auto / skill / burst levels

Three rows (Normal Attack, Elemental Skill, Elemental Burst), each `Lv. N`.
The game shows the *boosted* level when C3/C5 raised it; GOOD wants the base.
Two ways to correct, use both: (a) boosted numbers render in a distinct
colour — detect it; (b) per-character table of which talent C3 and C5 boost
(GO's character data has it) and subtract 3 when that constellation is
unlocked (that is all Inventory Kamera does).

### 5. Bag → Character Development Items / Materials — counts (defer)

Names only appear in the detail panel; counts only on the grid tiles (small,
faded on the bottom row). A different template kind (grid cell OCR) for a
field GO does not use. Skip until a consumer asks.

### Not useful / not ours

- Character roster (left list): portraits and levels, no names → needs icon
  recognition, and the Attributes page gives the same data with a name.
- Character → Weapon tab: duplicates Bag → Weapons.
- Enka.Network / HoYoLAB: server-side data without any screen reading
  (Enka: showcase only, ≤8 characters; HoYoLAB: everything, needs a login
  cookie). Worth knowing as the ceiling, not a scanner feature.

## Character screens, measured (fixtures/screens/character-*.png, 1080p)

All three tabs share a header `Pyro / Bennett` at (130,28)–(480,80): element
word and name in one line, split on `/`. The Traveler shows `<element> /
<player name>` → unknown name + element → `Traveler<Element>`. The active
tab is the label with a white glow: ≥1000 near-white pixels in its band
(x 100–480, ±25 px around y = 155 / 224 / 294 / 363 / 433 / 502); inactive
labels have none. That is the sub-template selector, no OCR needed.

Each character template captures two rects and stacks them into one
composite "panel" (header 360×60 over the right column (1400,100)–(1920,900),
520×860 total) so the recorder, Review tab, fixtures and export_lines treat
it exactly like the Bag panel. Regions below are in screen coordinates.

- **Attributes**: name (1462,128,340,42); `Level 70 / 70` (1462,205,340,40) —
  the cap is dim (125,97,100) on (89,38,33), min-channel threshold ~90
  separates it; ascension from the cap. Stars, HP/ATK/DEF rows are
  available for validation (name must equal the header name).
- **Constellation**: six nodes at (1520,278) (1572,388) (1610,498)
  (1608,610) (1573,720) (1500,832). Unlocked nodes have a bright ring:
  mean brightness of the annulus r=30–40 is 0.72–0.75 vs 0.21–0.30 locked
  (hue-independent, so every element works). Count = constellation.
- **Talents**: `Lv. N` at (1600,168,100,28) auto, (1600,259,100,28) skill,
  (1600,351,100,28) burst; names sit above each (cream, ~y-30). The screen shows the
  *boosted* level when C3/C5 raised it, in cyan (mean (63, 227, 227), hue 180°)
  instead of white (`fixtures/screens/character-talents-c6.png`: Xinyan C6,
  base 1/1/1 shown as 1 / 4 / 4). Rule: count cyan text pixels in the level
  region (R<120, G>150, B>150); any → subtract 3. No per-character table.

## Design direction

Today the profile is one panel + one parse fn. The natural growth is a list
of **templates** per game: `{ capture rect, anchors, regions, parse }` →
one of `Artifact | Weapon | Character`; the detector tries templates in
order and the store gains `weapons` / `characters` upserts (weapons dedup on
key+level+refinement+location, characters replace by key). Recorder and
Review tab work per template. The line model is shared — same font; each new
template adds lines to the corpus, not a new model.

Order: weapons (small, reuses everything), then the three character tabs
together (one feature: "scan a character"), materials never unless asked.
