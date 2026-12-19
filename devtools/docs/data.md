# Data Tab (Enemy Tables, Kill Tracker & Checks)

Fast, filterable, sortable tables computed live from `romfs` + `--mod` (`devtools/src/tables.rs`, `GET /api/tables/summary`), using `--data` by default and optionally enriched with `--longshot-mod <dir>` metadata.

## Sub-Tabs

- **Enemy Kinds:** Every vanilla and custom `Enemy_*` kind, with `Name`, `Actor Kind`, `Goal`, `Placeable` (`random + hand`, `random`, `hand`, `no`), `Status` (`ready`, `needs work`, `broken`, `out of scope`), `Source` (`vanilla` / `custom`), `Family`, `Rank`, `Count`, `Note`, and one-click links to **Pack / AI** (`Graph`) and **Placements**.
- **Kill Tracker** *(filter view inside `Enemy Kinds`)*: Click the **`Kill Tracker`** chip in the filter bar to focus exclusively on `in_goal` enemy kinds and swap the columns to the 10 sortable weapon columns (`Sword`, `Bomb`, `Boomerang`, `Stick`, `Slingshot`, `Hammer`, `Din's Fire`, `Hookshot`, `Shield`, `Bow` rendered as `yes`, `no`, or blank dash), `Pairs` (`dies_by_combo`), and `can_kill` (flagged red if missing).
- **Placements:** Every placed enemy across all maps with `Map`, `Kind`, `Goal`, `Status` (`swapped`, `needs fixing`, `in scope, not yet`, `out of scope`), `Scope`, `Hash`, `Note`, and direct jumps to **`Map`** and **`Graph`**.
- **Gates:** Gates with gate goal/swap status, enemy counts, and links to **`Graph`** and **`Map`**. The read-only `AiGroups` table lives under **`RomFS` -> `AiGroups`** (`#tab=romfs&sub=groups`; legacy `#tab=data&sub=groups` links redirect).
- **Score Manager:** The randomizer's own settings page, where a click on a setting edits its Randomness and Difficulty scores (`#tab=data&sub=score_manager`, legacy `#tab=scores` and `#tab=data&sub=ui_manager` links redirect). It runs on a second port of this computer, and a change saves at once to `setting_scores.json` in the Data Folder. Ticks are kept beside it in `setting_scores.done.json`. After each change the bar shows the best that one seed can reach of both scores, and names the settings that keep it below 999. Started with `--stdio`, DevTools has no second port and the tab says so.
- **Checks:** All randomizer checks from `/api/search` (name, area, maps) with direct links to **`Map`** and **`Logic`** (Dependency Tree).

## Goal Bars

Placements, Enemy Kinds and Gates each open with a bar: done / goal (percent), then what is left. The counts are `placements_goal`, `kinds_goal` and `gates_goal` of `GET /api/tables/summary`, by the rules in `devtools/src/tables.rs`.

A kind is done when it can be placed at random or by hand (`can_be_randomly_placed` or `can_be_hand_placed`). The goal is every such kind, plus those still to be made placeable: the kinds that stand in the game as enemies, the custom kinds and the mimics. Not in it, unless already placeable: `_Dictionary` kinds, the kinds under `not_goal` in `goal-rules.json`, and kinds whose reason starts with `replaced by custom copy`, `out of scope:` or `always-respawning`. The `In Goal` and `Remaining` chips show the goal and what is left of it; `Randomly Placed` and `Hand Placed` filter by one flag each. Old `pool=rando` and `pool=spawnable` links open `In Goal`.

Where the three tables and the bars read `enemy_placements.json`, `enemy_kinds.json` and `gates.json` (`devtools/src/goals.rs`):
1. A Data path you set, when there is one.
2. With `--longshot-mod <dir>`, the git ref that `"goals"` in `<dir>/data/enemy-tables-source.json` names, read from the `ootrr` clone's last fetch. The bar shows the ref, its commit and its date. The checked-out branch does not matter.
3. Without that key, the folder the map editors use.

When a row has no goal field (`spot_geometry_status`; `can_be_randomly_placed` and `can_be_hand_placed`; `guards_can_be_swapped`), that bar reads `no goal data in <source>` and shows no number.

The Placements table lists what stands in the game files and, marked `added`, the placements OOTRR adds. The bar counts both, so `In Goal` is the same number as the goal. An enemy in the game files with no row in `enemy_placements.json` (Enemy Museum, boss rush rooms) is out of scope.

The map editors do not use the ref. They read and save the folder that `"worktree"` names, and the line under the bar shows it, so an edit saved there reaches these tables only once it is in the ref.

## Standalone vs `--longshot-mod` Mode

The source pills on the right of the toolbar show which data layers are active:
- **Standalone (no `--longshot-mod`):** Works out of the box from `romfs` + `ootrr` repo `data/` alone, computing counts, placements, packs, and `AiGroups` live.
- **With `--longshot-mod <dir>`:** Reads the enemy data (see Goal Bars for where from) and `<dir>/data/goal-rules.json` to apply custom goal rules, `needs fixing:` statuses, difficulty ranks, `dies_by_*` kill matrix, and placement exceptions.
