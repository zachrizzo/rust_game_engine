# Forge Bladeguard Game Data

`bladeguard.game.json` is the AI-editable source of truth for the Bladeguard
prototype. It controls the title, objective copy, material overrides, named
sounds, player setup, map boxes, destructible blocks, allies, enemy waves, and
pickups.

Useful fields for quick game changes:

- `objective`: HUD and menu mission text.
- `materials`: renderer material IDs mapped to `color`, `metallic`, and
  `roughness`.
- `sounds`: logical sound names mapped to clip paths and volume.
- `player`: spawn position, health, speed, jump, sprint, eye height, and mouse
  sensitivity.
- `map.static_boxes`: walls and cover.
- `map.destructible_blocks`: mineable/breakable blocks and optional drops.
- `allies`: friendly squad members.
- `waves[].enemies`: enemy names, kinds, and spawn positions.
- `pickups`: health and stamina pickups.

Sound clips live in `sounds/bladeguard/`. The current clips are lightweight
generated WAV placeholders, so replacing them with better authored sounds only
requires keeping the same paths or updating the `sounds` entries.

Validate data after edits:

```sh
cargo test -p forge-bladeguard-game
python3 -m json.tool games/forge_bladeguard/assets/bladeguard.game.json >/dev/null
```
