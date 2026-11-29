<!-- Generated from the catalog by `crates/overrust-compiler/tests/reference.rs`; do not edit. Regenerate with `BLESS=1 cargo test -p overrust-compiler --test reference`. -->

# Events

A rule's event follows `on`: `rule "Count deaths" on died { ... }`. A rule without `on` is `ongoing_global`. Player events run once for each player they concern.

| Event | Short names | Workshop | Per player |
|---|---|---|---|
| `ongoing_global` | `global`, `ongoing` | Ongoing - Global |  |
| `ongoing_each_player` | `each_player`, `player` | Ongoing - Each Player | yes |
| `player_earned_elimination` | `elimination` | Player Earned Elimination | yes |
| `player_dealt_final_blow` | `final_blow` | Player Dealt Final Blow | yes |
| `player_dealt_damage` | `dealt_damage` | Player Dealt Damage | yes |
| `player_took_damage` | `took_damage` | Player Took Damage | yes |
| `player_died` | `died`, `death` | Player Died | yes |
| `player_dealt_healing` | `dealt_healing` | Player Dealt Healing | yes |
| `player_received_healing` | `received_healing` | Player Received Healing | yes |
| `player_joined_match` | `joined` | Player Joined Match | yes |
| `player_left_match` | `left` | Player Left Match | yes |
| `player_dealt_knockback` | `dealt_knockback` | Player Dealt Knockback | yes |
| `player_received_knockback` | `received_knockback` | Player Received Knockback | yes |
| `subroutine` |  | Subroutine |  |
