<!-- Generated from the catalog by `crates/overrust-compiler/tests/reference.rs`; do not edit. Regenerate with `BLESS=1 cargo test -p overrust-compiler --test reference`. -->

# Actions

Actions are statements: `small_message(event_player(), "hi");`. Arguments may be given by position or by name (`create_hud_text(visible_to: all_players(), header: "x")`), and the ones left out take the game's defaults. Many values also have an operator or a shorter form; see [the language guide](../language.md).

226 actions.

### `abort`

```
abort()
```

Workshop: Abort
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `abort_if`

```
abort_if(condition: Bool)
```

Workshop: Abort If
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `abort_if_condition_is_false`

```
abort_if_condition_is_false()
```

Workshop: Abort If Condition Is False
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `abort_if_condition_is_true`

```
abort_if_condition_is_true()
```

Workshop: Abort If Condition Is True
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `add_health_pool_to_player`

```
add_health_pool_to_player(player: Players, health_type: HealthType, max_health: Number, recoverable: Bool, reevaluation: Bool)
```

Workshop: Add Health Pool To Player
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `health_type`: `Armor`
* `max_health`: `100`
* `recoverable`: `True`
* `reevaluation`: `True`

### `allow_button`

```
allow_button(player: Players, button: Button)
```

Workshop: Allow Button

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`

### `apply_impulse`

```
apply_impulse(player: Players, direction: Vector, speed: Number, relative: Relative, motion: Motion)
```

Workshop: Apply Impulse

Defaults, as the game inserts them:

* `player`: `Event Player`
* `direction`: `Vector(0, 0, 0)`
* `speed`: `0`
* `relative`: `To World`
* `motion`: `Cancel Contrary Motion`

### `attach_players`

```
attach_players(child: Players, parent: Player, offset: Vector)
```

Workshop: Attach Players

Defaults, as the game inserts them:

* `child`: `Event Player`
* `parent`: `Event Player`
* `offset`: `Vector(0, 0, 0)`

### `big_message`

```
big_message(visible_to: Players, header: Any)
```

Workshop: Big Message

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `header`: `Custom String("")`

### `break`

```
break()
```

Workshop: Break
* its name is a keyword: usually written with OverRust's own syntax (see the language guide); `r#name(...)` calls the action itself

### `call_subroutine`

```
call_subroutine(subroutine: variable)
```

Workshop: Call Subroutine
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `cancel_primary_action`

```
cancel_primary_action(player: Players)
```

Workshop: Cancel Primary Action

Defaults, as the game inserts them:

* `player`: `Event Player`

### `chase_global_var_at_rate`

```
chase_global_var_at_rate(variable: variable, destination: Any, rate: Number, reevaluation: ChaseRateReevaluation)
```

Workshop: Chase Global Variable At Rate
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `destination`: `0`
* `rate`: `0`
* `reevaluation`: `Destination and Rate`

### `chase_global_var_over_time`

```
chase_global_var_over_time(variable: variable, destination: Any, duration: Number, reevaluation: ChaseTimeReevaluation)
```

Workshop: Chase Global Variable Over Time
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `destination`: `0`
* `duration`: `0`
* `reevaluation`: `Destination and Duration`

### `chase_player_var_at_rate`

```
chase_player_var_at_rate(player: Players, variable: variable, destination: Any, rate: Number, reevaluation: ChaseRateReevaluation)
```

Workshop: Chase Player Variable At Rate
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `destination`: `0`
* `rate`: `0`
* `reevaluation`: `Destination and Rate`

### `chase_player_var_over_time`

```
chase_player_var_over_time(player: Players, variable: variable, destination: Any, duration: Number, reevaluation: ChaseTimeReevaluation)
```

Workshop: Chase Player Variable Over Time
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `destination`: `0`
* `duration`: `0`
* `reevaluation`: `Destination and Duration`

### `clear_status`

```
clear_status(player: Players, status: Status)
```

Workshop: Clear Status

Defaults, as the game inserts them:

* `player`: `Event Player`
* `status`: `Hacked`

### `communicate`

```
communicate(player: Players, type: CommunicateType)
```

Workshop: Communicate

Defaults, as the game inserts them:

* `player`: `Event Player`
* `type`: `Voice Line Up`

### `continue`

```
continue()
```

Workshop: Continue
* its name is a keyword: usually written with OverRust's own syntax (see the language guide); `r#name(...)` calls the action itself

### `create_beam_effect`

```
create_beam_effect(visible_to: Players, type: BeamEffect, start_position: Vector, end_position: Vector, color: Color, reevaluation: EffectReevaluation)
```

Workshop: Create Beam Effect
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `type`: `Good Beam`
* `start_position`: `Event Player`
* `end_position`: `Event Player`
* `color`: `Color(White)`
* `reevaluation`: `Visible To Position and Radius`

### `create_dummy_bot`

```
create_dummy_bot(hero: Hero, team: Team, slot: Number, position: Vector, facing: Vector)
```

Workshop: Create Dummy Bot

Defaults, as the game inserts them:

* `hero`: `Hero(Ana)`
* `team`: `All Teams`
* `slot`: `-1`
* `position`: `Vector(0, 0, 0)`
* `facing`: `Vector(0, 0, 0)`

### `create_effect`

```
create_effect(visible_to: Players, type: Effect, color: Color, position: Vector, radius: Number, reevaluation: EffectReevaluation)
```

Workshop: Create Effect
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `type`: `Sphere`
* `color`: `Color(White)`
* `position`: `Vector(0, 0, 0)`
* `radius`: `1`
* `reevaluation`: `Visible To Position and Radius`

### `create_homing_projectile`

```
create_homing_projectile(projectile_type: ProjectileEffect, player: Player, start_position: Vector, direction: Vector, relative: Relative, modify_health_type: ModifyHealthType, affected_team: Team, amount: Number, amount_scalar: Number, explosion_radius: Number, explosion_effect: PlayEffect, explosion_sound_effect: PlayEffect, oversize: Number, speed: Number, lifetime: Number, impulse: Number, homing_target: Player, homing_strength: Number)
```

Workshop: Create Homing Projectile
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `projectile_type`: `Orb Projectile`
* `player`: `Event Player`
* `start_position`: `Null`
* `direction`: `Null`
* `relative`: `To World`
* `modify_health_type`: `Damage`
* `affected_team`: `All Teams`
* `amount`: `1`
* `amount_scalar`: `1`
* `explosion_radius`: `0`
* `explosion_effect`: `Bad Explosion`
* `explosion_sound_effect`: `Explosion Sound`
* `oversize`: `0`
* `speed`: `1`
* `lifetime`: `1`
* `impulse`: `0`
* `homing_target`: `Null`
* `homing_strength`: `1`

### `create_hud_text`

```
create_hud_text(visible_to: Players, header: Any, subheader: Any, text: Any, location: HudLocation, sort_order: Number, header_color: Color, subheader_color: Color, text_color: Color, reevaluation: HudReevaluation, spectators: SpectatorVisibility)
```

Workshop: Create HUD Text
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `header`: `Custom String("")`
* `subheader`: `Null`
* `text`: `Null`
* `location`: `Left`
* `sort_order`: `0`
* `header_color`: `Color(White)`
* `subheader_color`: `Color(White)`
* `text_color`: `Color(White)`
* `reevaluation`: `Visible To and String`
* `spectators`: `Default Visibility`

### `create_icon`

```
create_icon(visible_to: Players, position: Vector, icon: Icon, reevaluation: IconReevaluation, icon_color: Color, show_when_offscreen: Bool)
```

Workshop: Create Icon
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `position`: `Vector(0, 0, 0)`
* `icon`: `Arrow: Down`
* `reevaluation`: `Visible To and Position`
* `icon_color`: `Color(White)`
* `show_when_offscreen`: `True`

### `create_in_world_text`

```
create_in_world_text(visible_to: Players, header: Any, position: Vector, scale: Number, clipping: Clipping, reevaluation: InWorldTextReevaluation, text_color: Color, spectators: SpectatorVisibility)
```

Workshop: Create In-World Text
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `header`: `Custom String("")`
* `position`: `Vector(0, 0, 0)`
* `scale`: `1`
* `clipping`: `Clip Against Surfaces`
* `reevaluation`: `Visible To Position and String`
* `text_color`: `Color(White)`
* `spectators`: `Default Visibility`

### `create_progress_bar_hud_text`

```
create_progress_bar_hud_text(visible_to: Players, value: Number, text: Any, location: HudLocation, sort_order: Number, progress_bar_color: Color, text_color: Color, reevaluation: ProgressBarHudReevaluation, non_team_spectators: SpectatorVisibility)
```

Workshop: Create Progress Bar HUD Text
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `value`: `0`
* `text`: `Custom String("")`
* `location`: `Left`
* `sort_order`: `0`
* `progress_bar_color`: `Color(White)`
* `text_color`: `Color(White)`
* `reevaluation`: `Visible To Values and Color`
* `non_team_spectators`: `Default Visibility`

### `create_progress_bar_in_world_text`

```
create_progress_bar_in_world_text(visible_to: Players, value: Number, text: Any, position: Vector, scale: Number, clipping: Clipping, progress_bar_color: Color, text_color: Color, reevaluation: ProgressBarInWorldReevaluation, non_team_spectators: SpectatorVisibility)
```

Workshop: Create Progress Bar In-World Text
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `value`: `0`
* `text`: `Custom String("")`
* `position`: `Event Player`
* `scale`: `1`
* `clipping`: `Clip Against Surfaces`
* `progress_bar_color`: `Color(White)`
* `text_color`: `Color(White)`
* `reevaluation`: `Visible To Values and Color`
* `non_team_spectators`: `Default Visibility`

### `create_projectile`

```
create_projectile(projectile_type: ProjectileEffect, player: Player, start_position: Vector, direction: Vector, relative: Relative, modify_health_type: ModifyHealthType, affected_team: Team, amount: Number, amount_scalar: Number, explosion_radius: Number, explosion_effect: PlayEffect, explosion_sound_effect: PlayEffect, oversize: Number, speed: Number, lifetime: Number, impulse: Number, ricochet_count: Number, gravity: Number)
```

Workshop: Create Projectile
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `projectile_type`: `Orb Projectile`
* `player`: `Event Player`
* `start_position`: `Null`
* `direction`: `Null`
* `relative`: `To World`
* `modify_health_type`: `Damage`
* `affected_team`: `All Teams`
* `amount`: `1`
* `amount_scalar`: `1`
* `explosion_radius`: `0`
* `explosion_effect`: `Bad Explosion`
* `explosion_sound_effect`: `Explosion Sound`
* `oversize`: `0`
* `speed`: `1`
* `lifetime`: `1`
* `impulse`: `0`
* `ricochet_count`: `0`
* `gravity`: `0`

### `create_projectile_effect`

```
create_projectile_effect(visible_to: Players, projectile_type: ProjectileEffect, friendly_to: Players, position: Vector, direction: Vector, oversize: Number, reevaluation: ProjectileEffectReevaluation)
```

Workshop: Create Projectile Effect
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `projectile_type`: `Orb Projectile`
* `friendly_to`: `Null`
* `position`: `Event Player`
* `direction`: `Vector(0, 0, 0)`
* `oversize`: `0`
* `reevaluation`: `Visible To Position Direction and Size`

### `damage`

```
damage(player: Players, damager: Player, amount: Number)
```

Workshop: Damage

Defaults, as the game inserts them:

* `player`: `Event Player`
* `damager`: `Null`
* `amount`: `0`

### `declare_match_draw`

```
declare_match_draw()
```

Workshop: Declare Match Draw

### `declare_player_victory`

```
declare_player_victory(player: Player)
```

Workshop: Declare Player Victory

Defaults, as the game inserts them:

* `player`: `Event Player`

### `declare_round_draw`

```
declare_round_draw()
```

Workshop: Declare Round Draw

### `declare_round_victory`

```
declare_round_victory(round_winning_team: Team)
```

Workshop: Declare Round Victory

Defaults, as the game inserts them:

* `round_winning_team`: `All Teams`

### `declare_team_victory`

```
declare_team_victory(team: Team)
```

Workshop: Declare Team Victory

Defaults, as the game inserts them:

* `team`: `All Teams`

### `destroy_all_dummy_bots`

```
destroy_all_dummy_bots()
```

Workshop: Destroy All Dummy Bots

### `destroy_all_effects`

```
destroy_all_effects()
```

Workshop: Destroy All Effects

### `destroy_all_hud_text`

```
destroy_all_hud_text()
```

Workshop: Destroy All HUD Text

### `destroy_all_icons`

```
destroy_all_icons()
```

Workshop: Destroy All Icons

### `destroy_all_in_world_text`

```
destroy_all_in_world_text()
```

Workshop: Destroy All In-World Text

### `destroy_all_progress_bar_hud_text`

```
destroy_all_progress_bar_hud_text()
```

Workshop: Destroy All Progress Bar HUD Text

### `destroy_all_progress_bar_in_world_text`

```
destroy_all_progress_bar_in_world_text()
```

Workshop: Destroy All Progress Bar In-World Text

### `destroy_dummy_bot`

```
destroy_dummy_bot(team: Team, slot: Number)
```

Workshop: Destroy Dummy Bot

Defaults, as the game inserts them:

* `team`: `All Teams`
* `slot`: `0`

### `destroy_effect`

```
destroy_effect(entity: EntityId)
```

Workshop: Destroy Effect

Defaults, as the game inserts them:

* `entity`: `Last Created Entity`

### `destroy_hud_text`

```
destroy_hud_text(text_id: TextId)
```

Workshop: Destroy HUD Text

Defaults, as the game inserts them:

* `text_id`: `Last Text ID`

### `destroy_icon`

```
destroy_icon(entity: EntityId)
```

Workshop: Destroy Icon

Defaults, as the game inserts them:

* `entity`: `Last Created Entity`

### `destroy_in_world_text`

```
destroy_in_world_text(text_id: TextId)
```

Workshop: Destroy In-World Text

Defaults, as the game inserts them:

* `text_id`: `Last Text ID`

### `destroy_progress_bar_hud_text`

```
destroy_progress_bar_hud_text(text_id: TextId)
```

Workshop: Destroy Progress Bar HUD Text

Defaults, as the game inserts them:

* `text_id`: `Last Text ID`

### `destroy_progress_bar_in_world_text`

```
destroy_progress_bar_in_world_text(text_id: TextId)
```

Workshop: Destroy Progress Bar In-World Text

Defaults, as the game inserts them:

* `text_id`: `Last Text ID`

### `detach_players`

```
detach_players(children: Players)
```

Workshop: Detach Players

Defaults, as the game inserts them:

* `children`: `Event Player`

### `disable_built_in_game_mode_announcer`

```
disable_built_in_game_mode_announcer()
```

Workshop: Disable Built-In Game Mode Announcer

### `disable_built_in_game_mode_completion`

```
disable_built_in_game_mode_completion()
```

Workshop: Disable Built-In Game Mode Completion

### `disable_built_in_game_mode_music`

```
disable_built_in_game_mode_music()
```

Workshop: Disable Built-In Game Mode Music

### `disable_built_in_game_mode_respawning`

```
disable_built_in_game_mode_respawning(player: Players)
```

Workshop: Disable Built-In Game Mode Respawning

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_built_in_game_mode_scoring`

```
disable_built_in_game_mode_scoring()
```

Workshop: Disable Built-In Game Mode Scoring

### `disable_death_spectate_all_players`

```
disable_death_spectate_all_players(player: Players)
```

Workshop: Disable Death Spectate All Players

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_death_spectate_target_hud`

```
disable_death_spectate_target_hud(player: Players)
```

Workshop: Disable Death Spectate Target HUD

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_game_mode_hud`

```
disable_game_mode_hud(player: Players)
```

Workshop: Disable Game Mode HUD

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_game_mode_in_world_ui`

```
disable_game_mode_in_world_ui(player: Players)
```

Workshop: Disable Game Mode In-World UI

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_hero_hud`

```
disable_hero_hud(player: Players)
```

Workshop: Disable Hero HUD

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_inspector_recording`

```
disable_inspector_recording()
```

Workshop: Disable Inspector Recording

### `disable_kill_feed`

```
disable_kill_feed(player: Players)
```

Workshop: Disable Kill Feed

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_messages`

```
disable_messages(player: Players)
```

Workshop: Disable Messages

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_movement_collision_with_environment`

```
disable_movement_collision_with_environment(player: Players, include_floors: Bool)
```

Workshop: Disable Movement Collision With Environment

Defaults, as the game inserts them:

* `player`: `Event Player`
* `include_floors`: `False`

### `disable_movement_collision_with_players`

```
disable_movement_collision_with_players(player: Players)
```

Workshop: Disable Movement Collision With Players

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_nameplates`

```
disable_nameplates(viewed_players: Players, viewing_players: Players)
```

Workshop: Disable Nameplates

Defaults, as the game inserts them:

* `viewed_players`: `Event Player`
* `viewing_players`: `All Players(All Teams)`

### `disable_scoreboard`

```
disable_scoreboard(player: Players)
```

Workshop: Disable Scoreboard

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_text_chat`

```
disable_text_chat(player: Players)
```

Workshop: Disable Text Chat

Defaults, as the game inserts them:

* `player`: `Event Player`

### `disable_voice_chat`

```
disable_voice_chat(player: Players, team_voice_chat: Bool, match_voice_chat: Bool, group_voice_chat: Bool)
```

Workshop: Disable Voice Chat

Defaults, as the game inserts them:

* `player`: `Event Player`
* `team_voice_chat`: `True`
* `match_voice_chat`: `True`
* `group_voice_chat`: `True`

### `disallow_button`

```
disallow_button(player: Players, button: Button)
```

Workshop: Disallow Button

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`

### `else`

```
else()
```

Workshop: Else
* its name is a keyword: usually written with OverRust's own syntax (see the language guide); `r#name(...)` calls the action itself

### `else_if`

```
else_if(condition: Bool)
```

Workshop: Else If
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `enable_built_in_game_mode_announcer`

```
enable_built_in_game_mode_announcer()
```

Workshop: Enable Built-In Game Mode Announcer

### `enable_built_in_game_mode_completion`

```
enable_built_in_game_mode_completion()
```

Workshop: Enable Built-In Game Mode Completion

### `enable_built_in_game_mode_music`

```
enable_built_in_game_mode_music()
```

Workshop: Enable Built-In Game Mode Music

### `enable_built_in_game_mode_respawning`

```
enable_built_in_game_mode_respawning(player: Players)
```

Workshop: Enable Built-In Game Mode Respawning

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_built_in_game_mode_scoring`

```
enable_built_in_game_mode_scoring()
```

Workshop: Enable Built-In Game Mode Scoring

### `enable_death_spectate_all_players`

```
enable_death_spectate_all_players(player: Players)
```

Workshop: Enable Death Spectate All Players

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_death_spectate_target_hud`

```
enable_death_spectate_target_hud(player: Players)
```

Workshop: Enable Death Spectate Target HUD

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_game_mode_hud`

```
enable_game_mode_hud(player: Players)
```

Workshop: Enable Game Mode HUD

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_game_mode_in_world_ui`

```
enable_game_mode_in_world_ui(player: Players)
```

Workshop: Enable Game Mode In-World UI

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_hero_hud`

```
enable_hero_hud(player: Players)
```

Workshop: Enable Hero HUD

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_inspector_recording`

```
enable_inspector_recording()
```

Workshop: Enable Inspector Recording

### `enable_kill_feed`

```
enable_kill_feed(player: Players)
```

Workshop: Enable Kill Feed

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_messages`

```
enable_messages(player: Players)
```

Workshop: Enable Messages

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_movement_collision_with_environment`

```
enable_movement_collision_with_environment(player: Players)
```

Workshop: Enable Movement Collision With Environment

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_movement_collision_with_players`

```
enable_movement_collision_with_players(player: Players)
```

Workshop: Enable Movement Collision With Players

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_nameplates`

```
enable_nameplates(viewed_players: Players, viewing_players: Players)
```

Workshop: Enable Nameplates

Defaults, as the game inserts them:

* `viewed_players`: `Event Player`
* `viewing_players`: `All Players(All Teams)`

### `enable_scoreboard`

```
enable_scoreboard(player: Players)
```

Workshop: Enable Scoreboard

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_text_chat`

```
enable_text_chat(player: Players)
```

Workshop: Enable Text Chat

Defaults, as the game inserts them:

* `player`: `Event Player`

### `enable_voice_chat`

```
enable_voice_chat(player: Players, team_voice_chat: Bool, match_voice_chat: Bool, group_voice_chat: Bool)
```

Workshop: Enable Voice Chat

Defaults, as the game inserts them:

* `player`: `Event Player`
* `team_voice_chat`: `True`
* `match_voice_chat`: `True`
* `group_voice_chat`: `True`

### `end`

```
end()
```

Workshop: End
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `for_global_var`

```
for_global_var(control_variable: variable, range_start: Number, range_stop: Number, step: Number)
```

Workshop: For Global Variable
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

Defaults, as the game inserts them:

* `range_start`: `0`
* `step`: `1`

### `for_player_var`

```
for_player_var(control_player: Player, control_variable: variable, range_start: Number, range_stop: Number, step: Number)
```

Workshop: For Player Variable
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

Defaults, as the game inserts them:

* `control_player`: `Event Player`
* `range_start`: `0`
* `step`: `1`

### `go_to_assemble_heroes`

```
go_to_assemble_heroes()
```

Workshop: Go To Assemble Heroes

### `heal`

```
heal(player: Players, healer: Player, amount: Number)
```

Workshop: Heal

Defaults, as the game inserts them:

* `player`: `Event Player`
* `healer`: `Null`
* `amount`: `0`

### `if`

```
if(condition: Bool)
```

Workshop: If
* its name is a keyword: usually written with OverRust's own syntax (see the language guide); `r#name(...)` calls the action itself

### `kill`

```
kill(player: Players, killer: Player)
```

Workshop: Kill

Defaults, as the game inserts them:

* `player`: `Event Player`
* `killer`: `Null`

### `log_to_inspector`

```
log_to_inspector(text: Any)
```

Workshop: Log To Inspector

Defaults, as the game inserts them:

* `text`: `Custom String("")`

### `loop`

```
loop()
```

Workshop: Loop
* its name is a keyword: usually written with OverRust's own syntax (see the language guide); `r#name(...)` calls the action itself

### `loop_if`

```
loop_if(condition: Bool)
```

Workshop: Loop If
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `loop_if_condition_is_false`

```
loop_if_condition_is_false()
```

Workshop: Loop If Condition Is False
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `loop_if_condition_is_true`

```
loop_if_condition_is_true()
```

Workshop: Loop If Condition Is True
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

### `modify_global_var`

```
modify_global_var(variable: variable, operation: Operation, value: Any)
```

Workshop: Modify Global Variable

Defaults, as the game inserts them:

* `operation`: `Add`
* `value`: `0`

### `modify_global_var_at_index`

```
modify_global_var_at_index(variable: variable, index: Number, operation: Operation, value: Any)
```

Workshop: Modify Global Variable At Index

Defaults, as the game inserts them:

* `index`: `0`
* `operation`: `Add`
* `value`: `0`

### `modify_player_score`

```
modify_player_score(player: Players, score: Number)
```

Workshop: Modify Player Score

Defaults, as the game inserts them:

* `player`: `Event Player`
* `score`: `0`

### `modify_player_var`

```
modify_player_var(player: Players, variable: variable, operation: Operation, value: Any)
```

Workshop: Modify Player Variable

Defaults, as the game inserts them:

* `player`: `Event Player`
* `operation`: `Add`
* `value`: `0`

### `modify_player_var_at_index`

```
modify_player_var_at_index(player: Players, variable: variable, index: Number, operation: Operation, value: Any)
```

Workshop: Modify Player Variable At Index

Defaults, as the game inserts them:

* `player`: `Event Player`
* `index`: `0`
* `operation`: `Add`
* `value`: `0`

### `modify_team_score`

```
modify_team_score(team: Team, score: Number)
```

Workshop: Modify Team Score

Defaults, as the game inserts them:

* `team`: `All Teams`
* `score`: `0`

### `move_player_to_team`

```
move_player_to_team(player: Players, team: Team, slot: Number)
```

Workshop: Move Player To Team

Defaults, as the game inserts them:

* `player`: `Event Player`
* `team`: `All Teams`
* `slot`: `-1`

### `pause_match_time`

```
pause_match_time()
```

Workshop: Pause Match Time

### `play_effect`

```
play_effect(visible_to: Players, type: PlayEffect, color: Color, position: Vector, radius: Number)
```

Workshop: Play Effect

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `type`: `Good Explosion`
* `color`: `Color(White)`
* `position`: `Vector(0, 0, 0)`
* `radius`: `1`

### `preload_hero`

```
preload_hero(player: Players, hero: Hero)
```

Workshop: Preload Hero

Defaults, as the game inserts them:

* `player`: `Event Player`
* `hero`: `Hero(Ana)`

### `press_button`

```
press_button(player: Players, button: Button)
```

Workshop: Press Button

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`

### `remove_all_health_pools_from_player`

```
remove_all_health_pools_from_player(player: Players)
```

Workshop: Remove All Health Pools From Player

Defaults, as the game inserts them:

* `player`: `Event Player`

### `remove_health_pool_from_player`

```
remove_health_pool_from_player(health_pool_id: HealthPoolId)
```

Workshop: Remove Health Pool From Player

Defaults, as the game inserts them:

* `health_pool_id`: `Last Created Health Pool`

### `remove_player`

```
remove_player(player: Players)
```

Workshop: Remove Player

Defaults, as the game inserts them:

* `player`: `Event Player`

### `reset_player_hero_availability`

```
reset_player_hero_availability(player: Players)
```

Workshop: Reset Player Hero Availability

Defaults, as the game inserts them:

* `player`: `Event Player`

### `respawn`

```
respawn(player: Players)
```

Workshop: Respawn

Defaults, as the game inserts them:

* `player`: `Event Player`

### `restart_match`

```
restart_match()
```

Workshop: Restart Match

### `resurrect`

```
resurrect(player: Players)
```

Workshop: Resurrect

Defaults, as the game inserts them:

* `player`: `Event Player`

### `return_to_lobby`

```
return_to_lobby()
```

Workshop: Return To Lobby

### `set_ability_1_enabled`

```
set_ability_1_enabled(player: Players, enabled: Bool)
```

Workshop: Set Ability 1 Enabled

Defaults, as the game inserts them:

* `player`: `Event Player`
* `enabled`: `True`

### `set_ability_2_enabled`

```
set_ability_2_enabled(player: Players, enabled: Bool)
```

Workshop: Set Ability 2 Enabled

Defaults, as the game inserts them:

* `player`: `Event Player`
* `enabled`: `True`

### `set_ability_charge`

```
set_ability_charge(player: Players, button: Button, charge_count: Number)
```

Workshop: Set Ability Charge

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`
* `charge_count`: `0`

### `set_ability_cooldown`

```
set_ability_cooldown(player: Players, button: Button, cooldown: Number)
```

Workshop: Set Ability Cooldown

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`
* `cooldown`: `0`

### `set_ability_resource`

```
set_ability_resource(player: Players, button: Button, resource_percent: Number)
```

Workshop: Set Ability Resource

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`
* `resource_percent`: `0`

### `set_aim_speed`

```
set_aim_speed(player: Players, turn_speed_percent: Number)
```

Workshop: Set Aim Speed

Defaults, as the game inserts them:

* `player`: `Event Player`
* `turn_speed_percent`: `100`

### `set_ammo`

```
set_ammo(player: Players, clip: Number, ammo: Number)
```

Workshop: Set Ammo

Defaults, as the game inserts them:

* `player`: `Event Player`
* `clip`: `0`
* `ammo`: `0`

### `set_crouch_enabled`

```
set_crouch_enabled(player: Players, enabled: Bool)
```

Workshop: Set Crouch Enabled

Defaults, as the game inserts them:

* `player`: `Event Player`
* `enabled`: `True`

### `set_damage_dealt`

```
set_damage_dealt(player: Players, damage_dealt_percent: Number)
```

Workshop: Set Damage Dealt

Defaults, as the game inserts them:

* `player`: `Event Player`
* `damage_dealt_percent`: `100`

### `set_damage_received`

```
set_damage_received(player: Players, damage_received_percent: Number)
```

Workshop: Set Damage Received

Defaults, as the game inserts them:

* `player`: `Event Player`
* `damage_received_percent`: `100`

### `set_environment_credit_player`

```
set_environment_credit_player(target: Players, environment_credit_player: Players)
```

Workshop: Set Environment Credit Player

Defaults, as the game inserts them:

* `target`: `Event Player`
* `environment_credit_player`: `Null`

### `set_facing`

```
set_facing(player: Players, direction: Vector, relative: Relative)
```

Workshop: Set Facing

Defaults, as the game inserts them:

* `player`: `Event Player`
* `direction`: `Vector(0, 0, 0)`
* `relative`: `To World`

### `set_global_var`

```
set_global_var(variable: variable, value: Any)
```

Workshop: Set Global Variable

Defaults, as the game inserts them:

* `value`: `0`

### `set_global_var_at_index`

```
set_global_var_at_index(variable: variable, index: Number, value: Any)
```

Workshop: Set Global Variable At Index

Defaults, as the game inserts them:

* `index`: `0`
* `value`: `0`

### `set_gravity`

```
set_gravity(player: Players, gravity_percent: Number)
```

Workshop: Set Gravity

Defaults, as the game inserts them:

* `player`: `Event Player`
* `gravity_percent`: `100`

### `set_healing_dealt`

```
set_healing_dealt(player: Players, healing_dealt_percent: Number)
```

Workshop: Set Healing Dealt

Defaults, as the game inserts them:

* `player`: `Event Player`
* `healing_dealt_percent`: `100`

### `set_healing_received`

```
set_healing_received(player: Players, healing_received_percent: Number)
```

Workshop: Set Healing Received

Defaults, as the game inserts them:

* `player`: `Event Player`
* `healing_received_percent`: `100`

### `set_invisible`

```
set_invisible(player: Players, invisible_to: InvisibleTo)
```

Workshop: Set Invisible

Defaults, as the game inserts them:

* `player`: `Event Player`
* `invisible_to`: `All`

### `set_jump_enabled`

```
set_jump_enabled(player: Players, enabled: Bool)
```

Workshop: Set Jump Enabled

Defaults, as the game inserts them:

* `player`: `Event Player`
* `enabled`: `True`

### `set_jump_vertical_speed`

```
set_jump_vertical_speed(player: Players, jump_vertical_speed_percent: Number)
```

Workshop: Set Jump Vertical Speed

Defaults, as the game inserts them:

* `player`: `Event Player`
* `jump_vertical_speed_percent`: `100`

### `set_knockback_dealt`

```
set_knockback_dealt(player: Players, knockback_dealt_percent: Number)
```

Workshop: Set Knockback Dealt

Defaults, as the game inserts them:

* `player`: `Event Player`
* `knockback_dealt_percent`: `100`

### `set_knockback_received`

```
set_knockback_received(player: Players, knockback_received_percent: Number)
```

Workshop: Set Knockback Received

Defaults, as the game inserts them:

* `player`: `Event Player`
* `knockback_received_percent`: `100`

### `set_match_time`

```
set_match_time(time: Number)
```

Workshop: Set Match Time

Defaults, as the game inserts them:

* `time`: `0`

### `set_max_ammo`

```
set_max_ammo(player: Players, clip: Number, max_ammo: Number)
```

Workshop: Set Max Ammo

Defaults, as the game inserts them:

* `player`: `Event Player`
* `clip`: `0`
* `max_ammo`: `0`

### `set_max_health`

```
set_max_health(player: Players, health_percent: Number)
```

Workshop: Set Max Health

Defaults, as the game inserts them:

* `player`: `Event Player`
* `health_percent`: `100`

### `set_melee_enabled`

```
set_melee_enabled(player: Players, enabled: Bool)
```

Workshop: Set Melee Enabled

Defaults, as the game inserts them:

* `player`: `Event Player`
* `enabled`: `True`

### `set_move_speed`

```
set_move_speed(player: Players, move_speed_percent: Number)
```

Workshop: Set Move Speed

Defaults, as the game inserts them:

* `player`: `Event Player`
* `move_speed_percent`: `100`

### `set_objective_description`

```
set_objective_description(visible_to: Players, header: Any, reevaluation: HudReevaluation)
```

Workshop: Set Objective Description
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `header`: `Custom String("")`
* `reevaluation`: `Visible To and String`

### `set_player_allowed_heroes`

```
set_player_allowed_heroes(player: Players, hero: [Hero])
```

Workshop: Set Player Allowed Heroes

Defaults, as the game inserts them:

* `player`: `Event Player`
* `hero`: `All Heroes`

### `set_player_health`

```
set_player_health(player: Players, amount: Number)
```

Workshop: Set Player Health

Defaults, as the game inserts them:

* `player`: `Event Player`
* `amount`: `0`

### `set_player_score`

```
set_player_score(player: Players, score: Number)
```

Workshop: Set Player Score

Defaults, as the game inserts them:

* `player`: `Event Player`
* `score`: `0`

### `set_player_var`

```
set_player_var(player: Players, variable: variable, value: Any)
```

Workshop: Set Player Variable

Defaults, as the game inserts them:

* `player`: `Event Player`
* `value`: `0`

### `set_player_var_at_index`

```
set_player_var_at_index(player: Players, variable: variable, index: Number, value: Any)
```

Workshop: Set Player Variable At Index

Defaults, as the game inserts them:

* `player`: `Event Player`
* `index`: `0`
* `value`: `0`

### `set_primary_fire_enabled`

```
set_primary_fire_enabled(player: Players, enabled: Bool)
```

Workshop: Set Primary Fire Enabled

Defaults, as the game inserts them:

* `player`: `Event Player`
* `enabled`: `True`

### `set_projectile_gravity`

```
set_projectile_gravity(player: Players, projectile_gravity_percent: Number)
```

Workshop: Set Projectile Gravity

Defaults, as the game inserts them:

* `player`: `Event Player`
* `projectile_gravity_percent`: `100`

### `set_projectile_speed`

```
set_projectile_speed(player: Players, projectile_speed_percent: Number)
```

Workshop: Set Projectile Speed

Defaults, as the game inserts them:

* `player`: `Event Player`
* `projectile_speed_percent`: `100`

### `set_reload_enabled`

```
set_reload_enabled(player: Players, enabled: Bool)
```

Workshop: Set Reload Enabled

Defaults, as the game inserts them:

* `player`: `Event Player`
* `enabled`: `True`

### `set_respawn_max_time`

```
set_respawn_max_time(player: Players, time: Number)
```

Workshop: Set Respawn Max Time

Defaults, as the game inserts them:

* `player`: `Event Player`
* `time`: `0`

### `set_secondary_fire_enabled`

```
set_secondary_fire_enabled(player: Players, enabled: Bool)
```

Workshop: Set Secondary Fire Enabled

Defaults, as the game inserts them:

* `player`: `Event Player`
* `enabled`: `True`

### `set_slow_motion`

```
set_slow_motion(speed_percent: Number)
```

Workshop: Set Slow Motion

Defaults, as the game inserts them:

* `speed_percent`: `100`

### `set_status`

```
set_status(player: Players, assister: Player, status: Status, duration: Number)
```

Workshop: Set Status

Defaults, as the game inserts them:

* `player`: `Event Player`
* `assister`: `Null`
* `status`: `Hacked`
* `duration`: `0`

### `set_team_score`

```
set_team_score(team: Team, score: Number)
```

Workshop: Set Team Score

Defaults, as the game inserts them:

* `team`: `All Teams`
* `score`: `0`

### `set_ultimate_ability_enabled`

```
set_ultimate_ability_enabled(player: Players, enabled: Bool)
```

Workshop: Set Ultimate Ability Enabled

Defaults, as the game inserts them:

* `player`: `Event Player`
* `enabled`: `True`

### `set_ultimate_charge`

```
set_ultimate_charge(player: Players, charge_percent: Number)
```

Workshop: Set Ultimate Charge

Defaults, as the game inserts them:

* `player`: `Event Player`
* `charge_percent`: `0`

### `set_weapon`

```
set_weapon(player: Players, weapon: Number)
```

Workshop: Set Weapon

Defaults, as the game inserts them:

* `player`: `Event Player`
* `weapon`: `1`

### `skip`

```
skip(number_of_actions: Number)
```

Workshop: Skip
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

Defaults, as the game inserts them:

* `number_of_actions`: `0`

### `skip_if`

```
skip_if(condition: Bool, number_of_actions: Number)
```

Workshop: Skip If
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

Defaults, as the game inserts them:

* `number_of_actions`: `0`

### `small_message`

```
small_message(visible_to: Players, header: Any)
```

Workshop: Small Message

Defaults, as the game inserts them:

* `visible_to`: `All Players(All Teams)`
* `header`: `Custom String("")`

### `start_accelerating`

```
start_accelerating(player: Players, direction: Vector, rate: Number, max_speed: Number, relative: Relative, reevaluation: AccelerationReevaluation)
```

Workshop: Start Accelerating
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `direction`: `Vector(0, 0, 0)`
* `rate`: `0`
* `max_speed`: `0`
* `relative`: `To World`
* `reevaluation`: `Direction Rate and Max Speed`

### `start_assist`

```
start_assist(assisters: Players, targets: Players, reevaluation: AssistReevaluation)
```

Workshop: Start Assist
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `assisters`: `Event Player`
* `targets`: `All Players(All Teams)`
* `reevaluation`: `Assisters and Targets`

### `start_camera`

```
start_camera(player: Players, eye_position: Vector, look_at_position: Vector, blend_speed: Number)
```

Workshop: Start Camera
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `eye_position`: `Vector(0, 0, 0)`
* `look_at_position`: `Vector(0, 0, 0)`
* `blend_speed`: `0`

### `start_damage_modification`

```
start_damage_modification(receivers: Players, damagers: Players, damage_percent: Number, reevaluation: DamageModificationReevaluation)
```

Workshop: Start Damage Modification
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `receivers`: `Event Player`
* `damagers`: `All Players(All Teams)`
* `damage_percent`: `100`
* `reevaluation`: `Receivers Damagers and Damage Percent`

### `start_damage_over_time`

```
start_damage_over_time(player: Players, damager: Player, duration: Number, damage_per_second: Number)
```

Workshop: Start Damage Over Time
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `damager`: `Null`
* `duration`: `0`
* `damage_per_second`: `0`

### `start_facing`

```
start_facing(player: Players, direction: Vector, turn_rate: Number, relative: Relative, reevaluation: FacingReevaluation)
```

Workshop: Start Facing
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `direction`: `Vector(0, 0, 0)`
* `turn_rate`: `0`
* `relative`: `To World`
* `reevaluation`: `Direction and Turn Rate`

### `start_forcing_dummy_bot_name`

```
start_forcing_dummy_bot_name(player: Players, name: String)
```

Workshop: Start Forcing Dummy Bot Name
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `name`: `Custom String("")`

### `start_forcing_player_outlines`

```
start_forcing_player_outlines(viewed_players: Players, viewing_players: Players, visible: Bool, color: Color, type: OutlineType)
```

Workshop: Start Forcing Player Outlines
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `viewed_players`: `Event Player`
* `viewing_players`: `All Players(All Teams)`
* `visible`: `True`
* `color`: `Color(White)`
* `type`: `Default`

### `start_forcing_player_position`

```
start_forcing_player_position(player: Players, position: Vector, reevaluation: Bool)
```

Workshop: Start Forcing Player Position
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `position`: `Vector(0, 0, 0)`
* `reevaluation`: `False`

### `start_forcing_player_to_be_hero`

```
start_forcing_player_to_be_hero(player: Players, hero: Hero)
```

Workshop: Start Forcing Player To Be Hero
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `hero`: `Hero(Ana)`

### `start_forcing_spawn_room`

```
start_forcing_spawn_room(team: Team, room: Number)
```

Workshop: Start Forcing Spawn Room
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `team`: `All Teams`
* `room`: `0`

### `start_forcing_throttle`

```
start_forcing_throttle(player: Players, min_forward: Number, max_forward: Number, min_backward: Number, max_backward: Number, min_sideways: Number, max_sideways: Number)
```

Workshop: Start Forcing Throttle
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `min_forward`: `0`
* `max_forward`: `0`
* `min_backward`: `0`
* `max_backward`: `0`
* `min_sideways`: `0`
* `max_sideways`: `0`

### `start_game_mode`

```
start_game_mode()
```

Workshop: Start Game Mode
* keeps evaluating its arguments after it runs

### `start_heal_over_time`

```
start_heal_over_time(player: Players, healer: Player, duration: Number, healing_per_second: Number)
```

Workshop: Start Heal Over Time
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `healer`: `Null`
* `duration`: `0`
* `healing_per_second`: `0`

### `start_healing_modification`

```
start_healing_modification(receivers: Players, healers: Players, healing_percent: Number, reevaluation: HealingModificationReevaluation)
```

Workshop: Start Healing Modification
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `receivers`: `Event Player`
* `healers`: `All Players(All Teams)`
* `healing_percent`: `100`
* `reevaluation`: `Receivers Healers and Healing Percent`

### `start_holding_button`

```
start_holding_button(player: Players, button: Button)
```

Workshop: Start Holding Button
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`

### `start_modifying_hero_voice_lines`

```
start_modifying_hero_voice_lines(player: Players, pitch_scalar: Number, reevaluation: Bool)
```

Workshop: Start Modifying Hero Voice Lines
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `pitch_scalar`: `1`
* `reevaluation`: `True`

### `start_rule`

```
start_rule(subroutine: variable, if_already_executing: StartRuleBehavior)
```

Workshop: Start Rule
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

Defaults, as the game inserts them:

* `if_already_executing`: `Restart Rule`

### `start_scaling_barriers`

```
start_scaling_barriers(player: Players, scale: Number, reevaluation: Bool)
```

Workshop: Start Scaling Barriers
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `scale`: `1`
* `reevaluation`: `True`

### `start_scaling_player`

```
start_scaling_player(player: Players, scale: Number, reevaluation: Bool)
```

Workshop: Start Scaling Player
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `scale`: `1`
* `reevaluation`: `True`

### `start_throttle_in_direction`

```
start_throttle_in_direction(player: Players, direction: Vector, magnitude: Number, relative: Relative, behavior: ThrottleBehavior, reevaluation: ThrottleReevaluation)
```

Workshop: Start Throttle In Direction
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `direction`: `Vector(0, 0, 0)`
* `magnitude`: `0`
* `relative`: `To World`
* `behavior`: `Replace Existing Throttle`
* `reevaluation`: `Direction and Magnitude`

### `start_transforming_throttle`

```
start_transforming_throttle(player: Players, x_axis_scalar: Number, y_axis_scalar: Number, relative_direction: Vector)
```

Workshop: Start Transforming Throttle
* keeps evaluating its arguments after it runs

Defaults, as the game inserts them:

* `player`: `Event Player`
* `x_axis_scalar`: `0`
* `y_axis_scalar`: `0`
* `relative_direction`: `Vector(0, 0, 0)`

### `stop_accelerating`

```
stop_accelerating(player: Players)
```

Workshop: Stop Accelerating

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_all_assists`

```
stop_all_assists()
```

Workshop: Stop All Assists

### `stop_all_damage_modifications`

```
stop_all_damage_modifications()
```

Workshop: Stop All Damage Modifications

### `stop_all_damage_over_time`

```
stop_all_damage_over_time(player: Players)
```

Workshop: Stop All Damage Over Time

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_all_heal_over_time`

```
stop_all_heal_over_time(player: Players)
```

Workshop: Stop All Heal Over Time

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_all_healing_modifications`

```
stop_all_healing_modifications()
```

Workshop: Stop All Healing Modifications

### `stop_assist`

```
stop_assist(assist_id: Any)
```

Workshop: Stop Assist

Defaults, as the game inserts them:

* `assist_id`: `Last Assist ID`

### `stop_camera`

```
stop_camera(player: Players)
```

Workshop: Stop Camera

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_chasing_global_var`

```
stop_chasing_global_var(variable: variable)
```

Workshop: Stop Chasing Global Variable

### `stop_chasing_player_var`

```
stop_chasing_player_var(player: Players, variable: variable)
```

Workshop: Stop Chasing Player Variable

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_damage_modification`

```
stop_damage_modification(damage_modification_id: DamageModId)
```

Workshop: Stop Damage Modification

Defaults, as the game inserts them:

* `damage_modification_id`: `Last Damage Modification ID`

### `stop_damage_over_time`

```
stop_damage_over_time(damage_over_time_id: DamageOverTimeId)
```

Workshop: Stop Damage Over Time

Defaults, as the game inserts them:

* `damage_over_time_id`: `Last Damage Over Time ID`

### `stop_facing`

```
stop_facing(player: Players)
```

Workshop: Stop Facing

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_forcing_dummy_bot_name`

```
stop_forcing_dummy_bot_name(player: Players)
```

Workshop: Stop Forcing Dummy Bot Name

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_forcing_player_outlines`

```
stop_forcing_player_outlines(viewed_players: Players, viewing_players: Players)
```

Workshop: Stop Forcing Player Outlines

Defaults, as the game inserts them:

* `viewed_players`: `Event Player`
* `viewing_players`: `All Players(All Teams)`

### `stop_forcing_player_position`

```
stop_forcing_player_position(player: Players)
```

Workshop: Stop Forcing Player Position

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_forcing_player_to_be_hero`

```
stop_forcing_player_to_be_hero(player: Players)
```

Workshop: Stop Forcing Player To Be Hero

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_forcing_spawn_room`

```
stop_forcing_spawn_room(team: Team)
```

Workshop: Stop Forcing Spawn Room

Defaults, as the game inserts them:

* `team`: `All Teams`

### `stop_forcing_throttle`

```
stop_forcing_throttle(player: Players)
```

Workshop: Stop Forcing Throttle

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_heal_over_time`

```
stop_heal_over_time(heal_over_time_id: HealOverTimeId)
```

Workshop: Stop Heal Over Time

Defaults, as the game inserts them:

* `heal_over_time_id`: `Last Heal Over Time ID`

### `stop_healing_modification`

```
stop_healing_modification(healing_modification_id: HealModId)
```

Workshop: Stop Healing Modification

Defaults, as the game inserts them:

* `healing_modification_id`: `Last Healing Modification ID`

### `stop_holding_button`

```
stop_holding_button(player: Players, button: Button)
```

Workshop: Stop Holding Button

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`

### `stop_modifying_hero_voice_lines`

```
stop_modifying_hero_voice_lines(player: Players)
```

Workshop: Stop Modifying Hero Voice Lines

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_modifying_voice_lines`

```
stop_modifying_voice_lines(player: Players)
```

Workshop: Stop Modifying Voice Lines
* deprecated: still accepted, superseded in the game

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_scaling_barriers`

```
stop_scaling_barriers(player: Players)
```

Workshop: Stop Scaling Barriers

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_scaling_player`

```
stop_scaling_player(player: Players)
```

Workshop: Stop Scaling Player

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_throttle_in_direction`

```
stop_throttle_in_direction(player: Players)
```

Workshop: Stop Throttle In Direction

Defaults, as the game inserts them:

* `player`: `Event Player`

### `stop_transforming_throttle`

```
stop_transforming_throttle(player: Players)
```

Workshop: Stop Transforming Throttle

Defaults, as the game inserts them:

* `player`: `Event Player`

### `teleport`

```
teleport(player: Players, position: Vector)
```

Workshop: Teleport

Defaults, as the game inserts them:

* `player`: `Event Player`
* `position`: `Vector(0, 0, 0)`

### `unpause_match_time`

```
unpause_match_time()
```

Workshop: Unpause Match Time

### `wait`

```
wait(time: Number, behavior: WaitBehavior)
```

Workshop: Wait
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

Defaults, as the game inserts them:

* `time`: `0`
* `behavior`: `Ignore Condition`

### `wait_until`

```
wait_until(continue_condition: Bool, timeout: Number)
```

Workshop: Wait Until
* control flow: usually written with `if`, `while`, `for`, `loop`, `break` and `continue`. The call exists so Workshop text decompiles exactly; a rule with a `skip` keeps its actions exactly as written

Defaults, as the game inserts them:

* `continue_condition`: `False`
* `timeout`: `0`

### `while`

```
while(condition: Bool)
```

Workshop: While
* its name is a keyword: usually written with OverRust's own syntax (see the language guide); `r#name(...)` calls the action itself

