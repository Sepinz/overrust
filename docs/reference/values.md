<!-- Generated from the catalog by `crates/overrust-compiler/tests/reference.rs`; do not edit. Regenerate with `BLESS=1 cargo test -p overrust-compiler --test reference`. -->

# Values

Values are expressions: `let d = distance_between(a, b);`. Arguments may be given by position or by name (`create_hud_text(visible_to: all_players(), header: "x")`), and the ones left out take the game's defaults. Many values also have an operator or a shorter form; see [the language guide](../language.md).

273 values.

### `ability_charge`

```
ability_charge(player: Player, button: Button) -> Number
```

Workshop: Ability Charge

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`

### `ability_cooldown`

```
ability_cooldown(player: Player, button: Button) -> Number
```

Workshop: Ability Cooldown

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`

### `ability_icon_string`

```
ability_icon_string(hero: Hero, button: Button) -> String
```

Workshop: Ability Icon String

Defaults, as the game inserts them:

* `hero`: `Hero(Ana)`
* `button`: `Button(Primary Fire)`

### `ability_resource`

```
ability_resource(player: Player, button: Button) -> Number
```

Workshop: Ability Resource

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`

### `abs`

```
abs(value: Number) -> Number
```

Workshop: Absolute Value

Defaults, as the game inserts them:

* `value`: `0`

### `acos_deg`

```
acos_deg(value: Number) -> Number
```

Workshop: Arccosine In Degrees

Defaults, as the game inserts them:

* `value`: `0`

### `acos_rad`

```
acos_rad(value: Number) -> Number
```

Workshop: Arccosine In Radians

Defaults, as the game inserts them:

* `value`: `0`

### `add`

```
add(left: Any, right: Any) -> Any
```

Workshop: Add

Defaults, as the game inserts them:

* `left`: `0`
* `right`: `0`

### `all_damage_heroes`

```
all_damage_heroes() -> [Hero]
```

Workshop: All Damage Heroes

### `all_dead_players`

```
all_dead_players(team: Team) -> [Player]
```

Workshop: All Dead Players

Defaults, as the game inserts them:

* `team`: `All Teams`

### `all_heroes`

```
all_heroes() -> [Hero]
```

Workshop: All Heroes

### `all_living_players`

```
all_living_players(team: Team) -> [Player]
```

Workshop: All Living Players

Defaults, as the game inserts them:

* `team`: `All Teams`

### `all_players`

```
all_players(team: Team) -> [Player]
```

Workshop: All Players

Defaults, as the game inserts them:

* `team`: `All Teams`

### `all_players_not_on_objective`

```
all_players_not_on_objective(team: Team) -> [Player]
```

Workshop: All Players Not On Objective

Defaults, as the game inserts them:

* `team`: `All Teams`

### `all_players_on_objective`

```
all_players_on_objective(team: Team) -> [Player]
```

Workshop: All Players On Objective

Defaults, as the game inserts them:

* `team`: `All Teams`

### `all_support_heroes`

```
all_support_heroes() -> [Hero]
```

Workshop: All Support Heroes

### `all_tank_heroes`

```
all_tank_heroes() -> [Hero]
```

Workshop: All Tank Heroes

### `allowed_heroes`

```
allowed_heroes(player: Player) -> [Hero]
```

Workshop: Allowed Heroes

Defaults, as the game inserts them:

* `player`: `Event Player`

### `altitude_of`

```
altitude_of(player: Player) -> Number
```

Workshop: Altitude Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `ammo`

```
ammo(player: Player, clip: Number) -> Number
```

Workshop: Ammo

Defaults, as the game inserts them:

* `player`: `Event Player`
* `clip`: `0`

### `and`

```
and(left: Bool, right: Bool) -> Bool
```

Workshop: And

Defaults, as the game inserts them:

* `left`: `True`
* `right`: `True`

### `angle_between_vectors`

```
angle_between_vectors(a: Vector, b: Vector) -> Number
```

Workshop: Angle Between Vectors

Defaults, as the game inserts them:

* `a`: `Vector(0, 0, 0)`
* `b`: `Vector(0, 0, 0)`

### `angle_difference`

```
angle_difference(a: Number, b: Number) -> Number
```

Workshop: Angle Difference

Defaults, as the game inserts them:

* `a`: `0`
* `b`: `0`

### `append_to_array`

```
append_to_array(array: [Any], value: Any) -> [Any]
```

Workshop: Append To Array

### `array`

```
array(value: Any) -> [Any]
```

Workshop: Array
* takes any number of arguments

Defaults, as the game inserts them:

* `value`: `Null`

### `array_contains`

```
array_contains(array: [Any], value: Any) -> Bool
```

Workshop: Array Contains

Defaults, as the game inserts them:

* `array`: `All Players(All Teams)`
* `value`: `Event Player`

### `array_slice`

```
array_slice(array: [Any], start_index: Number, count: Number) -> [Any]
```

Workshop: Array Slice

Defaults, as the game inserts them:

* `start_index`: `0`
* `count`: `0`

### `asin_deg`

```
asin_deg(value: Number) -> Number
```

Workshop: Arcsine In Degrees

Defaults, as the game inserts them:

* `value`: `0`

### `asin_rad`

```
asin_rad(value: Number) -> Number
```

Workshop: Arcsine In Radians

Defaults, as the game inserts them:

* `value`: `0`

### `assist_count`

```
assist_count() -> Number
```

Workshop: Assist Count

### `atan_deg`

```
atan_deg(numerator: Number, denominator: Number) -> Number
```

Workshop: Arctangent In Degrees

Defaults, as the game inserts them:

* `numerator`: `0`
* `denominator`: `1`

### `atan_rad`

```
atan_rad(numerator: Number, denominator: Number) -> Number
```

Workshop: Arctangent In Radians

Defaults, as the game inserts them:

* `numerator`: `0`
* `denominator`: `1`

### `attacker`

```
attacker() -> Player
```

Workshop: Attacker
* depends on the rule's event

### `backward`

```
backward() -> Vector
```

Workshop: Backward

### `button`

```
button(button: Button) -> Button
```

Workshop: Button

### `char_in_string`

```
char_in_string(string: String, index: Number) -> String
```

Workshop: Char In String

Defaults, as the game inserts them:

* `index`: `0`

### `closest_player_to`

```
closest_player_to(center: Vector, team: Team) -> Player
```

Workshop: Closest Player To

Defaults, as the game inserts them:

* `center`: `Vector(0, 0, 0)`
* `team`: `All Teams`

### `color`

```
color(color: Color) -> Color
```

Workshop: Color

### `compare`

```
compare(left: Any, op: Operator, right: Any) -> Bool
```

Workshop: Compare

Defaults, as the game inserts them:

* `left`: `0`
* `op`: `==`
* `right`: `0`

### `control_mode_scoring_percentage`

```
control_mode_scoring_percentage(team: Team) -> Number
```

Workshop: Control Mode Scoring Percentage

Defaults, as the game inserts them:

* `team`: `All Teams`

### `control_mode_scoring_team`

```
control_mode_scoring_team() -> Team
```

Workshop: Control Mode Scoring Team

### `cos_deg`

```
cos_deg(angle: Number) -> Number
```

Workshop: Cosine From Degrees

Defaults, as the game inserts them:

* `angle`: `0`

### `cos_rad`

```
cos_rad(angle: Number) -> Number
```

Workshop: Cosine From Radians

Defaults, as the game inserts them:

* `angle`: `0`

### `count_of`

```
count_of(array: [Any]) -> Number
```

Workshop: Count Of

### `cross_product`

```
cross_product(a: Vector, b: Vector) -> Vector
```

Workshop: Cross Product

Defaults, as the game inserts them:

* `a`: `Vector(0, 0, 0)`
* `b`: `Vector(0, 0, 0)`

### `current_array_element`

```
current_array_element() -> Any
```

Workshop: Current Array Element
* depends on the rule's event

### `current_array_index`

```
current_array_index() -> Number
```

Workshop: Current Array Index
* depends on the rule's event

### `current_game_mode`

```
current_game_mode() -> GameMode
```

Workshop: Current Game Mode

### `current_map`

```
current_map() -> Map
```

Workshop: Current Map

### `custom_color`

```
custom_color(red: Number, green: Number, blue: Number, alpha: Number) -> Color
```

Workshop: Custom Color

Defaults, as the game inserts them:

* `red`: `255`
* `green`: `255`
* `blue`: `255`
* `alpha`: `255`

### `custom_string`

```
custom_string(string: String, arg0: Any, arg1: Any, arg2: Any) -> String
```

Workshop: Custom String

Defaults, as the game inserts them:

* `arg0`: `Null`
* `arg1`: `Null`
* `arg2`: `Null`

### `damage_modification_count`

```
damage_modification_count() -> Number
```

Workshop: Damage Modification Count

### `damage_over_time_count`

```
damage_over_time_count() -> Number
```

Workshop: Damage Over Time Count

### `direction_from_angles`

```
direction_from_angles(horizontal_angle: Number, vertical_angle: Number) -> Vector
```

Workshop: Direction From Angles

Defaults, as the game inserts them:

* `horizontal_angle`: `0`
* `vertical_angle`: `0`

### `direction_towards`

```
direction_towards(start_pos: Vector, end_pos: Vector) -> Vector
```

Workshop: Direction Towards

Defaults, as the game inserts them:

* `start_pos`: `Vector(0, 0, 0)`
* `end_pos`: `Vector(0, 0, 0)`

### `distance_between`

```
distance_between(start_pos: Vector, end_pos: Vector) -> Number
```

Workshop: Distance Between

Defaults, as the game inserts them:

* `start_pos`: `Vector(0, 0, 0)`
* `end_pos`: `Vector(0, 0, 0)`

### `divide`

```
divide(left: Any, right: Any) -> Any
```

Workshop: Divide

Defaults, as the game inserts them:

* `left`: `0`
* `right`: `0`

### `dot_product`

```
dot_product(a: Vector, b: Vector) -> Number
```

Workshop: Dot Product

Defaults, as the game inserts them:

* `a`: `Vector(0, 0, 0)`
* `b`: `Vector(0, 0, 0)`

### `down`

```
down() -> Vector
```

Workshop: Down

### `empty_array`

```
empty_array() -> [Any]
```

Workshop: Empty Array

### `entity_count`

```
entity_count() -> Number
```

Workshop: Entity Count

### `entity_exists`

```
entity_exists(entity: Any) -> Bool
```

Workshop: Entity Exists

Defaults, as the game inserts them:

* `entity`: `Last Created Entity`

### `evaluate_once`

```
evaluate_once(value: Any) -> Any
```

Workshop: Evaluate Once

### `event_ability`

```
event_ability() -> Button
```

Workshop: Event Ability
* depends on the rule's event

### `event_damage`

```
event_damage() -> Number
```

Workshop: Event Damage
* depends on the rule's event

### `event_direction`

```
event_direction() -> Vector
```

Workshop: Event Direction
* depends on the rule's event

### `event_healing`

```
event_healing() -> Number
```

Workshop: Event Healing
* depends on the rule's event

### `event_player`

```
event_player() -> Player
```

Workshop: Event Player
* depends on the rule's event

### `event_was_critical_hit`

```
event_was_critical_hit() -> Bool
```

Workshop: Event Was Critical Hit
* depends on the rule's event

### `event_was_environment`

```
event_was_environment() -> Bool
```

Workshop: Event Was Environment
* depends on the rule's event

### `event_was_health_pack`

```
event_was_health_pack() -> Bool
```

Workshop: Event Was Health Pack
* depends on the rule's event

### `eye_position`

```
eye_position(player: Player) -> Vector
```

Workshop: Eye Position

Defaults, as the game inserts them:

* `player`: `Event Player`

### `facing_direction_of`

```
facing_direction_of(player: Player) -> Vector
```

Workshop: Facing Direction Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `false`

```
false() -> Bool
```

Workshop: False

### `farthest_player_from`

```
farthest_player_from(center: Vector, team: Team) -> Player
```

Workshop: Farthest Player From

Defaults, as the game inserts them:

* `center`: `Vector(0, 0, 0)`
* `team`: `All Teams`

### `filtered_array`

```
filtered_array(array: [Any], condition: Bool) -> [Any]
```

Workshop: Filtered Array

Defaults, as the game inserts them:

* `array`: `All Players(All Teams)`
* `condition`: `Compare(Current Array Element, ==, 0)`

### `first_of`

```
first_of(array: [Any]) -> Any
```

Workshop: First Of

### `flag_position`

```
flag_position(team: Team) -> Vector
```

Workshop: Flag Position

Defaults, as the game inserts them:

* `team`: `All Teams`

### `forward`

```
forward() -> Vector
```

Workshop: Forward

### `game_mode`

```
game_mode(game_mode: GameMode) -> GameMode
```

Workshop: Game Mode

### `global_var`

```
global_var(variable: variable) -> Any
```

Workshop: Global Variable

### `has_spawned`

```
has_spawned(player: Player) -> Bool
```

Workshop: Has Spawned

Defaults, as the game inserts them:

* `player`: `Event Player`

### `has_status`

```
has_status(player: Player, status: Status) -> Bool
```

Workshop: Has Status

Defaults, as the game inserts them:

* `player`: `Event Player`
* `status`: `Hacked`

### `heal_over_time_count`

```
heal_over_time_count() -> Number
```

Workshop: Heal Over Time Count

### `healee`

```
healee() -> Player
```

Workshop: Healee
* depends on the rule's event

### `healer`

```
healer() -> Player
```

Workshop: Healer
* depends on the rule's event

### `healing_modification_count`

```
healing_modification_count() -> Number
```

Workshop: Healing Modification Count

### `health`

```
health(player: Player) -> Number
```

Workshop: Health

Defaults, as the game inserts them:

* `player`: `Event Player`

### `health_of_type`

```
health_of_type(player: Player, health: HealthType) -> Number
```

Workshop: Health Of Type

Defaults, as the game inserts them:

* `player`: `Event Player`
* `health`: `Health`

### `hero`

```
hero(hero: Hero) -> Hero
```

Workshop: Hero

### `hero_being_duplicated`

```
hero_being_duplicated(player: Player) -> Hero
```

Workshop: Hero Being Duplicated

Defaults, as the game inserts them:

* `player`: `Event Player`

### `hero_icon_string`

```
hero_icon_string(hero: Hero) -> String
```

Workshop: Hero Icon String

Defaults, as the game inserts them:

* `hero`: `Hero(Ana)`

### `hero_of`

```
hero_of(player: Player) -> Hero
```

Workshop: Hero Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `horizontal_angle_from_direction`

```
horizontal_angle_from_direction(direction: Vector) -> Number
```

Workshop: Horizontal Angle From Direction

Defaults, as the game inserts them:

* `direction`: `Vector(0, 0, 0)`

### `horizontal_angle_towards`

```
horizontal_angle_towards(player: Player, position: Vector) -> Number
```

Workshop: Horizontal Angle Towards

Defaults, as the game inserts them:

* `player`: `Event Player`
* `position`: `Vector(0, 0, 0)`

### `horizontal_facing_angle_of`

```
horizontal_facing_angle_of(player: Player) -> Number
```

Workshop: Horizontal Facing Angle Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `horizontal_speed_of`

```
horizontal_speed_of(player: Player) -> Number
```

Workshop: Horizontal Speed Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `host_player`

```
host_player() -> Player
```

Workshop: Host Player

### `icon_string`

```
icon_string(icon: Icon) -> String
```

Workshop: Icon String

Defaults, as the game inserts them:

* `icon`: `Arrow: Down`

### `if_then_else`

```
if_then_else(condition: Bool, then_value: Any, else_value: Any) -> Any
```

Workshop: If-Then-Else

Defaults, as the game inserts them:

* `condition`: `True`
* `then_value`: `0`
* `else_value`: `0`

### `index_of_array_value`

```
index_of_array_value(array: [Any], value: Any) -> Number
```

Workshop: Index Of Array Value

### `index_of_string_char`

```
index_of_string_char(string: String, char: String) -> Number
```

Workshop: Index Of String Char

### `input_binding_string`

```
input_binding_string(button: Button) -> String
```

Workshop: Input Binding String

Defaults, as the game inserts them:

* `button`: `Button(Primary Fire)`

### `is_alive`

```
is_alive(player: Player) -> Bool
```

Workshop: Is Alive

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_assembling_heroes`

```
is_assembling_heroes() -> Bool
```

Workshop: Is Assembling Heroes

### `is_between_rounds`

```
is_between_rounds() -> Bool
```

Workshop: Is Between Rounds

### `is_button_held`

```
is_button_held(player: Player, button: Button) -> Bool
```

Workshop: Is Button Held

Defaults, as the game inserts them:

* `player`: `Event Player`
* `button`: `Button(Primary Fire)`

### `is_communicating`

```
is_communicating(player: Player, type: Communication) -> Bool
```

Workshop: Is Communicating

Defaults, as the game inserts them:

* `player`: `Event Player`
* `type`: `Voice Line Up`

### `is_communicating_any`

```
is_communicating_any(player: Player) -> Bool
```

Workshop: Is Communicating Any

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_communicating_any_emote`

```
is_communicating_any_emote(player: Player) -> Bool
```

Workshop: Is Communicating Any Emote

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_communicating_any_spray`

```
is_communicating_any_spray(player: Player) -> Bool
```

Workshop: Is Communicating Any Spray

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_communicating_any_voice_line`

```
is_communicating_any_voice_line(player: Player) -> Bool
```

Workshop: Is Communicating Any Voice line

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_control_mode_point_locked`

```
is_control_mode_point_locked() -> Bool
```

Workshop: Is Control Mode Point Locked

### `is_crouching`

```
is_crouching(player: Player) -> Bool
```

Workshop: Is Crouching

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_ctf_mode_in_sudden_death`

```
is_ctf_mode_in_sudden_death() -> Bool
```

Workshop: Is CTF Mode In Sudden Death

### `is_dead`

```
is_dead(player: Player) -> Bool
```

Workshop: Is Dead

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_dummy_bot`

```
is_dummy_bot(player: Player) -> Bool
```

Workshop: Is Dummy Bot

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_duplicating`

```
is_duplicating(player: Player) -> Bool
```

Workshop: Is Duplicating

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_firing_primary`

```
is_firing_primary(player: Player) -> Bool
```

Workshop: Is Firing Primary

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_firing_secondary`

```
is_firing_secondary(player: Player) -> Bool
```

Workshop: Is Firing Secondary

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_flag_at_base`

```
is_flag_at_base(team: Team) -> Bool
```

Workshop: Is Flag At Base

Defaults, as the game inserts them:

* `team`: `All Teams`

### `is_flag_being_carried`

```
is_flag_being_carried(team: Team) -> Bool
```

Workshop: Is Flag Being Carried

Defaults, as the game inserts them:

* `team`: `All Teams`

### `is_game_in_progress`

```
is_game_in_progress() -> Bool
```

Workshop: Is Game In Progress

### `is_hero_being_played`

```
is_hero_being_played(hero: Hero, team: Team) -> Bool
```

Workshop: Is Hero Being Played

Defaults, as the game inserts them:

* `hero`: `Hero(Ana)`
* `team`: `All Teams`

### `is_in_air`

```
is_in_air(player: Player) -> Bool
```

Workshop: Is In Air

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_in_alternate_form`

```
is_in_alternate_form(player: Player) -> Bool
```

Workshop: Is In Alternate Form

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_in_line_of_sight`

```
is_in_line_of_sight(start_pos: Vector, end_pos: Vector, barriers: BarrierLos) -> Bool
```

Workshop: Is In Line of Sight

Defaults, as the game inserts them:

* `start_pos`: `Vector(0, 0, 0)`
* `end_pos`: `Vector(0, 0, 0)`
* `barriers`: `Barriers Do Not Block LOS`

### `is_in_setup`

```
is_in_setup() -> Bool
```

Workshop: Is In Setup

### `is_in_spawn_room`

```
is_in_spawn_room(player: Player) -> Bool
```

Workshop: Is In Spawn Room

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_in_view_angle`

```
is_in_view_angle(player: Player, location: Vector, view_angle: Number) -> Bool
```

Workshop: Is In View Angle

Defaults, as the game inserts them:

* `player`: `Event Player`
* `location`: `Vector(0, 0, 0)`
* `view_angle`: `90`

### `is_jumping`

```
is_jumping(player: Player) -> Bool
```

Workshop: Is Jumping

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_match_complete`

```
is_match_complete() -> Bool
```

Workshop: Is Match Complete

### `is_meleeing`

```
is_meleeing(player: Player) -> Bool
```

Workshop: Is Meleeing

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_moving`

```
is_moving(player: Player) -> Bool
```

Workshop: Is Moving

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_objective_complete`

```
is_objective_complete(number: Number) -> Bool
```

Workshop: Is Objective Complete

Defaults, as the game inserts them:

* `number`: `0`

### `is_on_ground`

```
is_on_ground(player: Player) -> Bool
```

Workshop: Is On Ground

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_on_objective`

```
is_on_objective(player: Player) -> Bool
```

Workshop: Is On Objective

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_on_wall`

```
is_on_wall(player: Player) -> Bool
```

Workshop: Is On Wall

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_portrait_on_fire`

```
is_portrait_on_fire(player: Player) -> Bool
```

Workshop: Is Portrait On Fire

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_reloading`

```
is_reloading(player: Player) -> Bool
```

Workshop: Is Reloading

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_standing`

```
is_standing(player: Player) -> Bool
```

Workshop: Is Standing

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_team_on_defense`

```
is_team_on_defense(team: Team) -> Bool
```

Workshop: Is Team On Defense

Defaults, as the game inserts them:

* `team`: `All Teams`

### `is_team_on_offense`

```
is_team_on_offense(team: Team) -> Bool
```

Workshop: Is Team On Offense

Defaults, as the game inserts them:

* `team`: `All Teams`

### `is_true_for_all`

```
is_true_for_all(array: [Any], condition: Bool) -> Bool
```

Workshop: Is True For All

Defaults, as the game inserts them:

* `array`: `All Players(All Teams)`
* `condition`: `Compare(Current Array Element, ==, 0)`

### `is_true_for_any`

```
is_true_for_any(array: [Any], condition: Bool) -> Bool
```

Workshop: Is True For Any

Defaults, as the game inserts them:

* `array`: `All Players(All Teams)`
* `condition`: `Compare(Current Array Element, ==, 0)`

### `is_using_ability_1`

```
is_using_ability_1(player: Player) -> Bool
```

Workshop: Is Using Ability 1

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_using_ability_2`

```
is_using_ability_2(player: Player) -> Bool
```

Workshop: Is Using Ability 2

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_using_ultimate`

```
is_using_ultimate(player: Player) -> Bool
```

Workshop: Is Using Ultimate

Defaults, as the game inserts them:

* `player`: `Event Player`

### `is_waiting_for_players`

```
is_waiting_for_players() -> Bool
```

Workshop: Is Waiting For Players

### `last_assist_id`

```
last_assist_id() -> Any
```

Workshop: Last Assist ID

### `last_created_entity`

```
last_created_entity() -> EntityId
```

Workshop: Last Created Entity

### `last_created_health_pool`

```
last_created_health_pool() -> HealthPoolId
```

Workshop: Last Created Health Pool

### `last_damage_modification_id`

```
last_damage_modification_id() -> DamageModId
```

Workshop: Last Damage Modification ID

### `last_damage_over_time_id`

```
last_damage_over_time_id() -> DamageOverTimeId
```

Workshop: Last Damage Over Time ID

### `last_heal_over_time_id`

```
last_heal_over_time_id() -> HealOverTimeId
```

Workshop: Last Heal Over Time ID

### `last_healing_modification_id`

```
last_healing_modification_id() -> HealModId
```

Workshop: Last Healing Modification ID

### `last_of`

```
last_of(array: [Any]) -> Any
```

Workshop: Last Of

### `last_text_id`

```
last_text_id() -> TextId
```

Workshop: Last Text ID

### `left`

```
left() -> Vector
```

Workshop: Left

### `local_player`

```
local_player() -> Player
```

Workshop: Local Player

### `local_vector_of`

```
local_vector_of(world_vector: Vector, relative_player: Player, transformation: Transform) -> Vector
```

Workshop: Local Vector Of

Defaults, as the game inserts them:

* `world_vector`: `Vector(0, 0, 0)`
* `relative_player`: `Event Player`
* `transformation`: `Rotation`

### `magnitude_of`

```
magnitude_of(vector: Vector) -> Number
```

Workshop: Magnitude Of

Defaults, as the game inserts them:

* `vector`: `Vector(0, 0, 0)`

### `map`

```
map(map: Map) -> Map
```

Workshop: Map

### `mapped_array`

```
mapped_array(array: [Any], mapping: Any) -> [Any]
```

Workshop: Mapped Array

Defaults, as the game inserts them:

* `array`: `All Players(All Teams)`
* `mapping`: `Current Array Element`

### `match_round`

```
match_round() -> Number
```

Workshop: Match Round

### `match_time`

```
match_time() -> Number
```

Workshop: Match Time

### `max`

```
max(left: Number, right: Number) -> Number
```

Workshop: Max

Defaults, as the game inserts them:

* `left`: `0`
* `right`: `0`

### `max_ammo`

```
max_ammo(player: Player, clip: Number) -> Number
```

Workshop: Max Ammo

Defaults, as the game inserts them:

* `player`: `Event Player`
* `clip`: `0`

### `max_health`

```
max_health(player: Player) -> Number
```

Workshop: Max Health

Defaults, as the game inserts them:

* `player`: `Event Player`

### `max_health_of_type`

```
max_health_of_type(player: Player, health: HealthType) -> Number
```

Workshop: Max Health Of Type

Defaults, as the game inserts them:

* `player`: `Event Player`
* `health`: `Health`

### `min`

```
min(left: Number, right: Number) -> Number
```

Workshop: Min

Defaults, as the game inserts them:

* `left`: `0`
* `right`: `0`

### `modulo`

```
modulo(left: Number, right: Number) -> Number
```

Workshop: Modulo

Defaults, as the game inserts them:

* `left`: `0`
* `right`: `0`

### `multiply`

```
multiply(left: Any, right: Any) -> Any
```

Workshop: Multiply

Defaults, as the game inserts them:

* `left`: `0`
* `right`: `0`

### `nearest_walkable_position`

```
nearest_walkable_position(position: Vector) -> Vector
```

Workshop: Nearest Walkable Position

Defaults, as the game inserts them:

* `position`: `Vector(0, 0, 0)`

### `normalize`

```
normalize(vector: Vector) -> Vector
```

Workshop: Normalize

Defaults, as the game inserts them:

* `vector`: `Vector(0, 0, 0)`

### `normalized_health`

```
normalized_health(player: Player) -> Number
```

Workshop: Normalized Health

Defaults, as the game inserts them:

* `player`: `Event Player`

### `not`

```
not(value: Bool) -> Bool
```

Workshop: Not

Defaults, as the game inserts them:

* `value`: `True`

### `null`

```
null() -> Any
```

Workshop: Null

### `number`

```
number(value: Number) -> Number
```

Workshop: Number

Defaults, as the game inserts them:

* `value`: `0`

### `number_of_dead_players`

```
number_of_dead_players(team: Team) -> Number
```

Workshop: Number Of Dead Players

Defaults, as the game inserts them:

* `team`: `All Teams`

### `number_of_deaths`

```
number_of_deaths(player: Player) -> Number
```

Workshop: Number Of Deaths

Defaults, as the game inserts them:

* `player`: `Event Player`

### `number_of_eliminations`

```
number_of_eliminations(player: Player) -> Number
```

Workshop: Number Of Eliminations

Defaults, as the game inserts them:

* `player`: `Event Player`

### `number_of_final_blows`

```
number_of_final_blows(player: Player) -> Number
```

Workshop: Number Of Final Blows

Defaults, as the game inserts them:

* `player`: `Event Player`

### `number_of_heroes`

```
number_of_heroes(hero: Hero, team: Team) -> Number
```

Workshop: Number Of Heroes

Defaults, as the game inserts them:

* `hero`: `Hero(Ana)`
* `team`: `All Teams`

### `number_of_living_players`

```
number_of_living_players(team: Team) -> Number
```

Workshop: Number Of Living Players

Defaults, as the game inserts them:

* `team`: `All Teams`

### `number_of_players`

```
number_of_players(team: Team) -> Number
```

Workshop: Number Of Players

Defaults, as the game inserts them:

* `team`: `All Teams`

### `number_of_players_on_objective`

```
number_of_players_on_objective(team: Team) -> Number
```

Workshop: Number Of Players On Objective

Defaults, as the game inserts them:

* `team`: `All Teams`

### `number_of_slots`

```
number_of_slots(team: Team) -> Number
```

Workshop: Number Of Slots

Defaults, as the game inserts them:

* `team`: `All Teams`

### `objective_index`

```
objective_index() -> Number
```

Workshop: Objective Index

### `objective_position`

```
objective_position(number: Number) -> Vector
```

Workshop: Objective Position

Defaults, as the game inserts them:

* `number`: `0`

### `opposite_team_of`

```
opposite_team_of(team: Team) -> Team
```

Workshop: Opposite Team Of

Defaults, as the game inserts them:

* `team`: `All Teams`

### `or`

```
or(left: Bool, right: Bool) -> Bool
```

Workshop: Or

Defaults, as the game inserts them:

* `left`: `True`
* `right`: `True`

### `payload_position`

```
payload_position() -> Vector
```

Workshop: Payload Position

### `payload_progress_percentage`

```
payload_progress_percentage() -> Number
```

Workshop: Payload Progress Percentage

### `player_carrying_flag`

```
player_carrying_flag(team: Team) -> Player
```

Workshop: Player Carrying Flag

Defaults, as the game inserts them:

* `team`: `All Teams`

### `player_closest_to_reticle`

```
player_closest_to_reticle(player: Player, team: Team) -> Player
```

Workshop: Player Closest To Reticle

Defaults, as the game inserts them:

* `player`: `Event Player`
* `team`: `All Teams`

### `player_hero_stat`

```
player_hero_stat(player: Player, hero: Hero, stat: Statistic) -> Number
```

Workshop: Player Hero Stat

Defaults, as the game inserts them:

* `player`: `Event Player`
* `hero`: `Hero(Ana)`
* `stat`: `All Damage Dealt`

### `player_stat`

```
player_stat(player: Player, stat: Statistic) -> Number
```

Workshop: Player Stat

Defaults, as the game inserts them:

* `player`: `Event Player`
* `stat`: `All Damage Dealt`

### `player_var`

```
player_var(player: Player, variable: variable) -> Any
```

Workshop: Player Variable

Defaults, as the game inserts them:

* `player`: `Event Player`

### `players_in_slot`

```
players_in_slot(slot: Number, team: Team) -> Players
```

Workshop: Players In Slot

Defaults, as the game inserts them:

* `slot`: `0`
* `team`: `All Teams`

### `players_in_view_angle`

```
players_in_view_angle(player: Player, team: Team, view_angle: Number) -> [Player]
```

Workshop: Players in View Angle

Defaults, as the game inserts them:

* `player`: `Event Player`
* `team`: `All Teams`
* `view_angle`: `90`

### `players_on_hero`

```
players_on_hero(hero: Hero, team: Team) -> [Player]
```

Workshop: Players On Hero

Defaults, as the game inserts them:

* `hero`: `Hero(Ana)`
* `team`: `All Teams`

### `players_within_radius`

```
players_within_radius(center: Vector, radius: Number, team: Team, los_check: LosCheck) -> [Player]
```

Workshop: Players Within Radius

Defaults, as the game inserts them:

* `center`: `Vector(0, 0, 0)`
* `radius`: `0`
* `team`: `All Teams`
* `los_check`: `Off`

### `point_capture_percentage`

```
point_capture_percentage() -> Number
```

Workshop: Point Capture Percentage

### `position_of`

```
position_of(player: Player) -> Vector
```

Workshop: Position Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `raise_to_power`

```
raise_to_power(base: Number, exponent: Number) -> Number
```

Workshop: Raise To Power

Defaults, as the game inserts them:

* `base`: `0`
* `exponent`: `0`

### `random_integer`

```
random_integer(min: Number, max: Number) -> Number
```

Workshop: Random Integer

Defaults, as the game inserts them:

* `min`: `0`
* `max`: `1`

### `random_real`

```
random_real(min: Number, max: Number) -> Number
```

Workshop: Random Real

Defaults, as the game inserts them:

* `min`: `0`
* `max`: `1`

### `random_value_in_array`

```
random_value_in_array(array: [Any]) -> Any
```

Workshop: Random Value In Array

### `randomized_array`

```
randomized_array(array: [Any]) -> [Any]
```

Workshop: Randomized Array

### `ray_cast_hit_normal`

```
ray_cast_hit_normal(start_pos: Vector, end_pos: Vector, include: Players, exclude: Players, include_player_objects: Bool) -> Vector
```

Workshop: Ray Cast Hit Normal

Defaults, as the game inserts them:

* `start_pos`: `Vector(0, 0, 0)`
* `end_pos`: `Vector(0, 0, 0)`
* `include`: `All Players(All Teams)`
* `exclude`: `Event Player`
* `include_player_objects`: `True`

### `ray_cast_hit_player`

```
ray_cast_hit_player(start_pos: Vector, end_pos: Vector, include: Players, exclude: Players, include_player_objects: Bool) -> Player
```

Workshop: Ray Cast Hit Player

Defaults, as the game inserts them:

* `start_pos`: `Vector(0, 0, 0)`
* `end_pos`: `Vector(0, 0, 0)`
* `include`: `All Players(All Teams)`
* `exclude`: `Event Player`
* `include_player_objects`: `True`

### `ray_cast_hit_position`

```
ray_cast_hit_position(start_pos: Vector, end_pos: Vector, include: Players, exclude: Players, include_player_objects: Bool) -> Vector
```

Workshop: Ray Cast Hit Position

Defaults, as the game inserts them:

* `start_pos`: `Vector(0, 0, 0)`
* `end_pos`: `Vector(0, 0, 0)`
* `include`: `All Players(All Teams)`
* `exclude`: `Event Player`
* `include_player_objects`: `True`

### `remove_from_array`

```
remove_from_array(array: [Any], value: Any) -> [Any]
```

Workshop: Remove From Array

### `right`

```
right() -> Vector
```

Workshop: Right

### `round_to_integer`

```
round_to_integer(value: Number, rounding: Rounding) -> Number
```

Workshop: Round To Integer

Defaults, as the game inserts them:

* `value`: `0`
* `rounding`: `Up`

### `score_of`

```
score_of(player: Player) -> Number
```

Workshop: Score Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `server_load`

```
server_load() -> Number
```

Workshop: Server Load

### `server_load_average`

```
server_load_average() -> Number
```

Workshop: Server Load Average

### `server_load_peak`

```
server_load_peak() -> Number
```

Workshop: Server Load Peak

### `shown_color`

```
shown_color(entity: Any, viewer: Player) -> Color
```

Workshop: Test Shown Color
* tests only: not an element of the game; the simulator answers it, in `#[test]` functions run by `overrust test` (docs/testing.md)

### `shown_position`

```
shown_position(entity: Any) -> Vector
```

Workshop: Test Shown Position
* tests only: not an element of the game; the simulator answers it, in `#[test]` functions run by `overrust test` (docs/testing.md)

### `shown_radius`

```
shown_radius(entity: Any) -> Number
```

Workshop: Test Shown Radius
* tests only: not an element of the game; the simulator answers it, in `#[test]` functions run by `overrust test` (docs/testing.md)

### `shown_sort_order`

```
shown_sort_order(entity: Any) -> Number
```

Workshop: Test Shown Sort Order
* tests only: not an element of the game; the simulator answers it, in `#[test]` functions run by `overrust test` (docs/testing.md)

### `shown_string`

```
shown_string(entity: Any, viewer: Player) -> String
```

Workshop: Test Shown String
* tests only: not an element of the game; the simulator answers it, in `#[test]` functions run by `overrust test` (docs/testing.md)

### `shown_to`

```
shown_to(entity: Any, player: Player) -> Bool
```

Workshop: Test Shown To
* tests only: not an element of the game; the simulator answers it, in `#[test]` functions run by `overrust test` (docs/testing.md)

### `shown_value`

```
shown_value(entity: Any) -> Number
```

Workshop: Test Shown Value
* tests only: not an element of the game; the simulator answers it, in `#[test]` functions run by `overrust test` (docs/testing.md)

### `sin_deg`

```
sin_deg(angle: Number) -> Number
```

Workshop: Sine From Degrees

Defaults, as the game inserts them:

* `angle`: `0`

### `sin_rad`

```
sin_rad(angle: Number) -> Number
```

Workshop: Sine From Radians

Defaults, as the game inserts them:

* `angle`: `0`

### `slot_of`

```
slot_of(player: Player) -> Number
```

Workshop: Slot Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `sorted_array`

```
sorted_array(array: [Any], value_rank: Any) -> [Any]
```

Workshop: Sorted Array

Defaults, as the game inserts them:

* `array`: `All Players(All Teams)`
* `value_rank`: `Current Array Element`

### `spawn_points`

```
spawn_points(team: Team) -> [EntityId]
```

Workshop: Spawn Points

Defaults, as the game inserts them:

* `team`: `All Teams`

### `speed_of`

```
speed_of(player: Player) -> Number
```

Workshop: Speed Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `speed_of_in_direction`

```
speed_of_in_direction(player: Player, direction: Vector) -> Number
```

Workshop: Speed Of In Direction

Defaults, as the game inserts them:

* `player`: `Event Player`
* `direction`: `Vector(0, 0, 0)`

### `sqrt`

```
sqrt(value: Number) -> Number
```

Workshop: Square Root

Defaults, as the game inserts them:

* `value`: `0`

### `string`

```
string(string: LocalizedString, arg0: Any, arg1: Any, arg2: Any) -> String
```

Workshop: String

Defaults, as the game inserts them:

* `arg0`: `Null`
* `arg1`: `Null`
* `arg2`: `Null`

### `string_contains`

```
string_contains(string: String, substring: String) -> Bool
```

Workshop: String Contains

### `string_length`

```
string_length(string: String) -> Number
```

Workshop: String Length

### `string_replace`

```
string_replace(string: String, pattern: String, replacement: String) -> String
```

Workshop: String Replace

### `string_slice`

```
string_slice(string: String, start_index: Number, length: Number) -> String
```

Workshop: String Slice

Defaults, as the game inserts them:

* `start_index`: `0`
* `length`: `0`

### `string_split`

```
string_split(string: String, separator: String) -> [String]
```

Workshop: String Split

### `subtract`

```
subtract(left: Any, right: Any) -> Any
```

Workshop: Subtract

Defaults, as the game inserts them:

* `left`: `0`
* `right`: `0`

### `tan_deg`

```
tan_deg(angle: Number) -> Number
```

Workshop: Tangent From Degrees

Defaults, as the game inserts them:

* `angle`: `0`

### `tan_rad`

```
tan_rad(angle: Number) -> Number
```

Workshop: Tangent From Radians

Defaults, as the game inserts them:

* `angle`: `0`

### `team`

```
team(team: Team) -> Team
```

Workshop: Team

### `team_of`

```
team_of(player: Player) -> Team
```

Workshop: Team Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `team_score`

```
team_score(team: Team) -> Number
```

Workshop: Team Score

Defaults, as the game inserts them:

* `team`: `All Teams`

### `text_count`

```
text_count() -> Number
```

Workshop: Text Count

### `throttle_of`

```
throttle_of(player: Player) -> Vector
```

Workshop: Throttle Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `total_time_elapsed`

```
total_time_elapsed() -> Number
```

Workshop: Total Time Elapsed

### `true`

```
true() -> Bool
```

Workshop: True

### `ultimate_charge_percent`

```
ultimate_charge_percent(player: Player) -> Number
```

Workshop: Ultimate Charge Percent

Defaults, as the game inserts them:

* `player`: `Event Player`

### `up`

```
up() -> Vector
```

Workshop: Up

### `update_every_frame`

```
update_every_frame(value: Any) -> Any
```

Workshop: Update Every Frame

Defaults, as the game inserts them:

* `value`: `Position Of(Event Player)`

### `value_in_array`

```
value_in_array(array: [Any], index: Number) -> Any
```

Workshop: Value In Array

Defaults, as the game inserts them:

* `index`: `0`

### `vector`

```
vector(x: Number, y: Number, z: Number) -> Vector
```

Workshop: Vector

Defaults, as the game inserts them:

* `x`: `0`
* `y`: `0`
* `z`: `0`

### `vector_towards`

```
vector_towards(start_pos: Vector, end_pos: Vector) -> Vector
```

Workshop: Vector Towards

Defaults, as the game inserts them:

* `start_pos`: `Vector(0, 0, 0)`
* `end_pos`: `Vector(0, 0, 0)`

### `velocity_of`

```
velocity_of(player: Player) -> Vector
```

Workshop: Velocity Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `vertical_angle_from_direction`

```
vertical_angle_from_direction(direction: Vector) -> Number
```

Workshop: Vertical Angle From Direction

Defaults, as the game inserts them:

* `direction`: `Vector(0, 0, 0)`

### `vertical_angle_towards`

```
vertical_angle_towards(player: Player, position: Vector) -> Number
```

Workshop: Vertical Angle Towards

Defaults, as the game inserts them:

* `player`: `Event Player`
* `position`: `Vector(0, 0, 0)`

### `vertical_facing_angle_of`

```
vertical_facing_angle_of(player: Player) -> Number
```

Workshop: Vertical Facing Angle Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `vertical_speed_of`

```
vertical_speed_of(player: Player) -> Number
```

Workshop: Vertical Speed Of

Defaults, as the game inserts them:

* `player`: `Event Player`

### `victim`

```
victim() -> Player
```

Workshop: Victim
* depends on the rule's event

### `weapon`

```
weapon(player: Player) -> Number
```

Workshop: Weapon

Defaults, as the game inserts them:

* `player`: `Event Player`

### `workshop_setting_combo`

```
workshop_setting_combo(category: String, name: String, default: Number, options: [String], sort_order: Number) -> Number
```

Workshop: Workshop Setting Combo
* every argument must be written as a literal

Defaults, as the game inserts them:

* `default`: `0`
* `sort_order`: `0`

### `workshop_setting_hero`

```
workshop_setting_hero(category: String, name: String, default: Hero, sort_order: Number) -> Hero
```

Workshop: Workshop Setting Hero
* every argument must be written as a literal

Defaults, as the game inserts them:

* `default`: `Ana`
* `sort_order`: `0`

### `workshop_setting_integer`

```
workshop_setting_integer(category: String, name: String, default: Number, min: Number, max: Number, sort_order: Number) -> Number
```

Workshop: Workshop Setting Integer
* every argument must be written as a literal

Defaults, as the game inserts them:

* `default`: `0`
* `min`: `0`
* `max`: `100`
* `sort_order`: `0`

### `workshop_setting_real`

```
workshop_setting_real(category: String, name: String, default: Number, min: Number, max: Number, sort_order: Number) -> Number
```

Workshop: Workshop Setting Real
* every argument must be written as a literal

Defaults, as the game inserts them:

* `default`: `0`
* `min`: `0`
* `max`: `100`
* `sort_order`: `0`

### `workshop_setting_toggle`

```
workshop_setting_toggle(category: String, name: String, default: Bool, sort_order: Number) -> Bool
```

Workshop: Workshop Setting Toggle
* every argument must be written as a literal

Defaults, as the game inserts them:

* `default`: `True`
* `sort_order`: `0`

### `world_vector_of`

```
world_vector_of(local_vector: Vector, relative_player: Player, transformation: Transform) -> Vector
```

Workshop: World Vector Of

Defaults, as the game inserts them:

* `local_vector`: `Vector(0, 0, 0)`
* `relative_player`: `Event Player`
* `transformation`: `Rotation`

### `x_component_of`

```
x_component_of(value: Vector) -> Number
```

Workshop: X Component Of

Defaults, as the game inserts them:

* `value`: `Vector(0, 0, 0)`

### `y_component_of`

```
y_component_of(value: Vector) -> Number
```

Workshop: Y Component Of

Defaults, as the game inserts them:

* `value`: `Vector(0, 0, 0)`

### `z_component_of`

```
z_component_of(value: Vector) -> Number
```

Workshop: Z Component Of

Defaults, as the game inserts them:

* `value`: `Vector(0, 0, 0)`

