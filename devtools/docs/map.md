# Map Tab & CLI (`ootrr-devtools`)

Interactive 3D WebGL viewer for every map's collision mesh, placed actors, OOTRR check annotations, mod diffs, actor links, and live game state, plus a headless CLI for geometry and placement queries.

## Top Ribbon Controls

Map controls live in a single top ribbon directly under the main tabs so switching tabs never shifts the layout:

- **Map ▾:** Searchable map selector (`_Child`, `_Adult`, dungeons, interiors).
- **Search input (`#q`), Presets, Layers, and Saved Queries:** Live query bar supporting exact matches (`=term`, `field=val`), quoted phrases, `OR` / `NOT` / `-`, parentheses, wildcards (`*`, `?`), and field prefixes (`hash:`, `map:`, `kind:`, `name:`, `drop:`, `tag:`, `file:`) across Gyaml, localized RomFS names, Banc/Instance names, OOTRR check names, drops, and decimal or hex hashes (with or without leading zeros). Click `?` for operator syntax, pick a built-in preset or saved query from the dropdown, click **+ Layer** to pin color-coded overlays in the layer bar (with per-layer toggles, colors, and Isolate mode), or click **Save** to store a query (managed under **Settings -> Map Search Queries**, with Owl `objmap_save.json` import/export).
- **Actors:** Opens the searchable in-map Actors drawer (`#act-panel`) with scope chips (All, Shown, Checks, Enemies, Layers, Modded), sorting, quick-jump, and `+ Layer` creation.
- **Checks ▾:** Global check finder across all maps (jumps straight to the right map and age).
- **Show ▾:** Toggle actor categories (17 sub-types grouped under Interesting, Land, Markers/Triggers, Effects/Walls, Props, with Interesting on by default) plus OOTRR data overlays (checks, reachable, collected, catalog filters).
- **View ▾:** Toggle enemy bounding boxes (`/api/boxes` from `RSDB/ActorInfo`), `*Area` trigger boxes, names and X-ray pins, then a "Collision" tick box (the collision mesh) with the surface classes under it (floor, steep slope, wall, ceiling, moves or switches, climbing, invisible wall, not known to stop Link, doesn't stop Link), greyed while Collision is off. Visual sliders underneath control pin size, actor shapes, and per-element opacity (collision mesh, water, actors, X-ray pins, enemy boxes, actor links), with a Reset Defaults button.
- Enemies are filtered only by the four origin boxes (vanilla, special, hand, generated) of the Enemies panel, and they drive the map's enemy actors and the data dots alike.
- **Mods ▾:** Appears when one or more `--mod` folders are loaded, letting you toggle each mod diff (`+added`, `moved`, `renamed`, `edited`, `-removed`).
- **Audit ▾:** Runs cross-map checks: *What doesn't match up* (data vs placement mismatches) and *Checks in one version of a map* (`/api/versions`).
- **Notes:** Appears only when warnings or diagnostics exist for the loaded map.

## Viewport, Navigation & Multi-Select

- **Camera:** Orbit (left-drag rotate, right-drag / Shift-drag pan, wheel zoom), Fly (`F` to toggle, `WASD`/`QE` move, `Shift` boost), or **2D** orthographic top-down (`2` to toggle, left-drag pans, right/Shift-drag rotates, wheel zooms). Press `T` for top-down and `R` to reset.
- **Minimap:** Toggle the corner 2D minimap from the viewport bar (`Minimap`). Drag on the minimap to pan the camera and scroll to zoom.
- **Labels:** Choose OOTRR name, RomFS localized (loaded asynchronously from `/api/romfs/loc`), Game's name, Vanilla item, Placed item, Hash, or None.
- **Height Cutoff:** Ultra-thin `30px` vertical slider tucked into the right margin (`off` / numeric Y cutoff) to slice roofs and upper floors out of view. Uncheck `Act` at the bottom of the slider to slice the collision mesh while keeping all actors visible.
- **Inspecting an Actor & Stacked Picker:** Click any pin to open its detail card, which shows transform, hash, RomFS localized name, Banc `Name` and `InstanceName`, OOTRR check/logic tree, **Linked actors** (dotted lines drawn in 3D for `Links`, `AiGroups`, `SimultaneousGroups`, and `FarDeleteGroups`), and direct jump buttons to **`Graph`** and **`Data`**. Clicking overlapping pins opens a stack picker popover where `Tab`, `Shift+Tab`, or repeated clicks cycle through every actor at that spot.
- **Batch Multi-Select (`Shift+Click`):** `Shift+Click` multiple actors (e.g. a cluster of pots) to highlight them with gold rings. The ribbon reveals **`N selected` → `Batch Name in Logic →`**, which opens the **Logic** tab with those exact actors pre-selected for batch enumeration.
- **Deep Links:** `http://127.0.0.1:47840/#map=<Map>&cam=orbit,<x>,<y>,<z>,<d>,<yaw>,<pitch>`.

## Owl Flights

**Owl Flights** on the ribbon opens a drawer with the game's four owl flights and your saved drafts. Choosing one opens its map and draws the owl's path (coloured by climb and dive, or by speed), Link's path, the camera's path and the camera's view. Play it, drag the frame slider, or tick **Cutscene Camera POV** to watch through the cutscene's camera.

- **New path:** type one owl position a line (`x, y, z` or `x y z`), or click the ground and press **Add current map cursor / camera target**. **Preview Path** draws the flight on the open map, and **Save Draft** keeps it.
- **Fixed lengths:** a new flight keeps the frames of the flight it is made from (1100 for an exit, 121 for the approach of a landing), so a long landing path is a fast one.
- **Exit:** the first second is the game's own pick-up, turned towards waypoint 2. The path then blends in over two seconds, so waypoints close to the start are not met exactly.
- **Landing:** the last waypoint is where the owl lets go. The rest of the scene is the game's own, turned and moved to fit. `drop_gap` is how much higher Link lands than he does in the game's own scene, measured from the ground.
- **Distance, speed and gradient range** cover the part where the owl carries Link. After a drop the game's own owl leaves at 0.74 units a frame, so the 0.45 limit doesn't apply there.
- **Terrain:** the owl, Link and the camera are checked against the map's collision. Invisible walls are passed. Contact is expected while Link is picked up and after he is dropped, so the owl's and Link's rows there are marked `grounded` and don't count.
- **Deep link:** `#map=<Map>&flight=<id>`, for the game's flights and saved drafts.
- **API:** `GET /api/flights`, `GET /api/flights/clearance?id=<id>`, `POST /api/flights/preview`, `POST /api/flights/save`. Drafts are kept in `owl-flight-drafts.json`, in the `data` folder of `--longshot-mod`, else in the `--data` folder.

## Live Game Tracking, Warp & Teleport

When a game is running (and `--no-live` is not set), `/api/live` polls once per second via `randomizer/mem` to show Link's live position, heading arrow, and collected checks. When *Follow Link* is enabled, *Auto-cut elevation to Link* can be toggled independently so Link tracking can run with or without automatic floor slicing. `link` in its answer says whether the position can be trusted: `placed` (Link is drawn), `loading` (a map is loading) or `waiting` (the position hasn't changed on this map yet). After a map change the game keeps the old map's position until the load ends, so Link is drawn from the first new one. A page that first looks after the load has ended sees no change, so without the control pipe below Link appears once he moves.

## RomFS Actors Subtab

Under **RomFS -> Actors**, `/api/romfs/actors` indexes every placed Static and Dynamic actor across all base maps (flag-switched variant maps share their base map's Banc files and are omitted with a note to avoid duplicates). The table shows display/check names, RomFS localized names, Gyaml, Banc/Instance names, drops, coordinates, and hashes, supports the same query language and presets as the Map tab, includes a **Unique Gyaml Summary** scope, surfaces any unreadable-file warnings above the table, and jumps straight to **Map** or **Graph**.

With `--longshot-mod <dir>` pointing to the Longshot modkit folder:
- **Control pipe:** for a game started with `HOS_CONTROL`, one read-only `subscribe` connection tells `/api/live` when a load has ended and when the last frame came. `stopped` is true after 5 seconds with no frame, and the page then warns that the game has stopped responding.
- **Warp here** (on a clicked Ground card): validates walkable ground via `spot` rules and sends `POST /api/warp` (origin-checked, user-owned game only).
- **Teleport to map** (top viewport bar): sends `POST /api/teleport` to jump to the open map's default entrance.

## Headless CLI

Run `ootrr-devtools help` for full options. Pass `--game <romfs>` or set `OOTRR_ROMFS`, and pass `--text` for human-readable output (default is single-line JSON).

| Command | Purpose |
|---|---|
| `maps [text]` | List maps matching name or area |
| `find <text>` | Search checks and actors across all maps by name, kind, or hash |
| `actors <map> [target]` | List placed actors (hash, position, yaw, checks) |
| `near <target> [--map <m>]` | Find valid standing positions to interact with an actor/check |
| `spot <map> <x> <y> <z> [--drop <n>]` | Test whether Link or `--for <enemy>` fits at a point (supports `--file points.json`) |
| `place <map>` / `wall <map>` | Sample valid floor or wall (Skulltula) placements |
| `tour <map> <target>` | Compute a short visit order across matching actors |
| `floor <map> <x> <y> <z>` | List floors/ceilings within `--reach` |
| `ray <map> <x> <y> <z> --to\|--dir` | Cast a collision ray and report the first blocking triangle |
| `judge <map> [target]` | Validate placement fit rules on existing actors |
| `audit <map>\|--all` / `show <check>` | Audit check placements, version flags, and optional SVG collision cross-sections (`--cut`) |
| `count <map>` / `datacount` | Actor and filter counts per map |

**Exit codes:** `0` answered, `1` nothing found / doesn't fit, `2` invalid input or unreadable file, `3` `audit`/`show` completed with unread maps or facts.
