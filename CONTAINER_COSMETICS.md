# Container colors

The Cosmetic Editor has **Pots**, **Crates**, and **Chests** groups. Pick a body color and an accent color for each reward category you want to highlight. The accent colors the pot shoulder, the wooden crate crossbeam, or the chest trim. The seven categories are small keys, boss keys, Pieces of Heart, Heart Containers, Gold Skulltula Tokens, major items, and other items.

A shuffled container uses its reward category’s selected colours. With a pot palette active, shuffled pots use their original clay whenever their reward category has no selected colours. With no pot palette, the upstream gold appearance applies. The editor starts with the palette below locked. Unlock a slot to include it when you roll colors or enable **Re-roll unlocked parts on every build**. You can still edit a locked color by hand. Resetting a slot restores its palette color. Color share strings preserve custom picks and explicit unlocks.

| Reward | Pot body / shoulder | Crate body / crossbeam | Chest body / trim |
|---|---|---|---|
| Small key | Silver / dark blue | Ivory / dark blue | Wood tone / silver |
| Boss key | Dark blue / gold | Dark blue / ivory | Dark blue / gold |
| Piece of Heart | Ivory / ruby | Ivory / bright red | Ruby / silver |
| Heart Container | Ivory / ruby | Bright red / ivory | Ruby / gold |
| Gold Skulltula Token | Charcoal / ivory | Charcoal / ivory | Charcoal / gold |
| Major item | Deep purple / charcoal | Deep purple / charcoal | Deep purple / charcoal |
| Other item | Original clay | Seed appearance | Seed appearance |

## Build behavior

The build resolves the placed reward, then reads the final container actors after chest sizing and gold-twin placement. The color pass clones the appearance resources it needs and assigns each variant to the relevant scene placements. It uses the original item grants and collection state. The wooden crate and pot masks are evaluated at each texture mip level. Wooden chests use the wood and metal regions of the albedo, and the ornate chest uses its separate body and panel textures.

The game build and the web Archipelago build use the same manual picks. For a seed build from the command line, for example:

```sh
ootrr build seed.ootrr GAME LOAD_DIR "Container colors" \
  --colors custom \
  --color-part 'container_pot_small_key_body=#d0d8ef' \
  --color-part 'container_pot_small_key_accent=#243d88'
```

CLI slot names follow `container_<pot|crate|chest>_<reward>_<body|accent>`. The reward IDs are `small_key`, `boss_key`, `piece`, `heart`, `skull`, `major`, and `junk`.

## Verification and coverage

- The asset regression builds and checks resource-size entries for representative pot, flying pot, crate, and chest variants against the v1.1.1 game dump.
- A Longshot smoke build with all three container shuffles enabled generated custom actor packs for pots, crates, and chests.
- In-game rendering is pending visual verification, particularly the trim and crossbeam masks. Special models such as invisible chests are outside the current coverage.

## Related startup fixes

The branch also carries two separate fixes. Boss shuffle now passes its pairing to the flag-staging function, repairing the upstream compile failure. Skip Zelda Meeting can be combined with Starting Zelda’s Lullaby. The starting-song pass supplies the song once, and the skip still grants a different item shuffled onto Impa’s check. The startup regression covers both cases.
