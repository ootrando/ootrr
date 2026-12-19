# Files Tab (RomFS Explorer)

A tree of the game's files under **`RomFS` -> `Files`**, the first sub-tab of the RomFS tab. The tab opens on it.

## What You Can Inspect

- **Tree:** the root lists the game's top-level folders. A folder opens on click and loads its children then, folders first. Each folder shows its readable name, how many files are below it, and the first line of its layout row's description. A description that starts with `Not checked:` is shown in grey italics.
- **Archives:** `.pack.zs`, `.sarc.zs` and `.blarc.zs` files open like folders. Their members are grouped by their inner folders.
- **Long folders:** a folder shows 500 children at a time, then a "Show 500 more" row.
- **Names:** every row shows its readable name. Hover a row for its real path.
- **Search:** the box above the tree finds files by real or readable name (2 letters or more, the first 200). Members of an archive are found once that archive has been opened in the tree. Clicking a result opens the tree down to it.
- **Layout notice:** the folder descriptions (`devtools/data/romfs-layout.json`) are built into DevTools and can optionally be overridden by `<--longshot-mod folder>/data/romfs-layout.json`. If an override file is bad, one line above the tree names the file and the error, and the tree still works with no descriptions.
- **Details:** the right-hand panel shows the selected file, member or folder, as the chosen mod has it (the game's copy with "Game only"):
  - its readable name, its real path (selectable), and its layout row's description (grey when it starts with `Not checked:`), source, edited by and format;
  - for a file: its size packed and unpacked, its zstd dictionary id, and its entry in the game's size table (`System/Resource`, shown as `Size table (game)`; with a mod chosen it is still the game's entry, not the mod's);
  - one button per viewer that can open it (the map, its AiGroups, its graph); a click goes to that page;
  - a preview by format: BYML as a tree that folds (open to the second level), an archive as its member list (click a member to select it), text as labels and text with a filter box, a texture as its picture, an AI graph or event flow as its counts, anything else as its first 256 bytes in hex, 16 to a line, with the reason it could not be read as its format;
  - for a folder: its description, its file count, its subfolder names and its examples.
- **Mod changes:** when DevTools has a mod loaded, a picker above the tree chooses one mod or "Game only" (the first mod by default). With a mod chosen:
  - files the mod adds show green, files and members it changes amber, and archive members it removes struck through;
  - each folder and archive shows `+N ~M`: how many files below it the mod adds and changes;
  - a "Changed only" box hides every row with no change at or below it (hidden with "Game only" or no mod);
  - while DevTools is still counting the changes after a mod is opened, "Counting changes..." shows above the tree and the page asks again every 2 seconds, then marks the tree;
  - the details panel of an added, changed or removed file gets a "Changes" section: for BYML a table of each changed key with its game and mod values (and how many more were cut), for an archive its added, removed and changed members with both sizes (click one to open its own changes), for text each changed label with both texts, for an AI graph or event flow both counts and a button to the graph with the mod on, for anything else both sizes and hashes; an added file shows its preview, a removed member the game's.

## Deep Links

`#tab=romfs&sub=files&path=<path>[&q=<text>][&mod=<i>|none][&changed=1]`

| Key | Meaning |
|---|---|
| `path` | The selected folder, archive, file or member. The tree opens down to it; a folder or archive in `path` is opened too. |
| `q` | The search text. |
| `mod` | The chosen mod by number (`/api/info` `mod_paths` order), or `none` for the game alone. Written whenever a mod is loaded; with no `mod`, the first mod is chosen. |
| `changed` | `1` when "Changed only" is on. |

`#tab=romfs` alone opens Files. An old `#tab=romfs&g=...` link with no `sub` still opens Graph.

## Backend Endpoints

| Endpoint | Used for |
|---|---|
| `GET /api/info` | The mod picker (`mod_paths`) |
| `GET /api/romfs/layout` | The layout notice |
| `GET /api/romfs/list?path=<p>&from=<n>[&mod=<i>][&changed=1]` | The children of a folder or archive, 500 at a time. With a loaded mod (`mod=<i>`; none given means the first mod, `mod=none` the game alone), each node has `change` (`none`, `added`, `changed`, `removed`) and, for a folder or archive, `below` (`added` and `changed` counts); files the mod adds are listed, and so are archive members it removes. `changed=1` keeps only nodes that changed or have a change below. `counting` is true while the changes are still being counted on open (the nodes then carry no marks); `changes_error` names a failed count. |
| `GET /api/romfs/search?q=<text>[&mod=<i>][&changed=1]` | The search results; with a loaded mod, files and members the mod adds are found too, and each hit has `change`; `changed=1` keeps only changed/added hits |
| `GET /api/romfs/file?path=<p>[&mod=<i>]` | The details panel. With a loaded mod (none given means the first mod, `mod=none` the game alone) a file, archive or member the mod has is read from the mod, so files, members and folders the mod adds have details too; a member the mod's archive lacks is read from the game's. 404 names the missing path, or `no loaded mod <i>`. |
| `GET /api/romfs/diff?path=<p>[&mod=<i>]` | What a loaded mod changed in one file or archive member (none given means the first mod; `mod=none` is refused with 400). `same: true` when both sides match once zstd is undone; an added file or member has `mod` (its preview) and a removed member `game`. A changed one has `diff` by format: BYML `keys` (`key` like `a/b/3/c`, `change`, `game`, `mod`; arrays by index, but the root `Actors` and `AiGroups` items by their `Hash`; at most 2000, the rest counted in `more`), an archive its differing `members` with both sizes and each member's own `path`, text its differing `labels`, an AI graph or event flow both counts and `viewers` with `&mod=<i>`, anything else (and a file its format cannot read, with `note`) `size` and `hash` (the size table's CRC-32 of the bytes) on both sides. |
