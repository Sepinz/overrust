# Overwatch 2 Workshop: Research Notes for the OverRust Compiler

Researched November 2026. Scope: the Workshop text format (copy/paste), its hard limits, execution and number semantics, server load, localization, known quirks, and changes from 2023 to 2026.

**Confidence labels used below**
- **OFFICIAL**: in-game help text, Blizzard staff posts or Blizzard news.
- **COMMUNITY**: workshop.codes wiki, forum posts, or a constant used by an established compiler (OverPy, OSTW). These are battle-tested but not guaranteed.
- **UNVERIFIED**: inferred or contested. Test this in-game before relying on it.

**Primary sources**
- workshop.codes wiki: https://workshop.codes/wiki
- OverPy (Zezombye), the most complete compiler and decompiler: https://github.com/Zezombye/overpy. Its `src/data/*.ts` files hold the datamined in-game names and descriptions in all 15 locales. Its `src/tests/decompiler/*.txt` files are real exported gamemodes, and they were used here as ground truth for the text format.
- OSTW (ItsDeltin), Overwatch Script To Workshop: https://github.com/ItsDeltin/Overwatch-Script-To-Workshop
- Blizzard forums, Workshop category: https://us.forums.blizzard.com/en/overwatch/c/workshop

The original 2019 launch article (https://overwatch.blizzard.com/en-us/news/22938941) is still a useful **OFFICIAL** source on semantics. Some of its numbers are now obsolete: it gives 26 variables (A to Z) and a 0.25 s minimum wait. Both values have since changed (see section 2).

---

## 1. The pasted text format

All examples below are copied verbatim (structure only) from real exports in OverPy's decompiler test corpus: https://github.com/Zezombye/overpy/tree/master/src/tests/decompiler. Files such as `mysteryUltimates.txt` and `z_uno.txt` are full gamemodes produced by the game's "Copy" button.

### 1.1 Top-level blocks (in export order)

```
settings
{
	main
	{
		Description: "..."
		Mode Name: "Mystery Ultimates"
	}
	lobby { ... }
	modes
	{
		Push
		{
			Competitive Rules: On
			disabled maps
			{
				Runasapi
			}
		}
		General
		{
			Limit Roles: 1 Tank 2 Offense 2 Support
		}
	}
	heroes { ... }
	extensions { ... }        <- Workshop Extensions (see 2.9); UNVERIFIED exact block name/placement
}

variables
{
	global:
		0: SHOULD_RESET_HEROES_ON_DESPAWN
		1: FORCE_NON_NATIVE_ULTIMATE
	player:
		0: trueHero
		1: ultimateHero
}

subroutines
{
	0: ChooseNewUltimateHero
	1: ProcessNewPriorityList
}

rule("Initial Global")
{
	event
	{
		Ongoing - Global;
	}

	conditions
	{
		...;
	}

	actions
	{
		...;
	}
}
```

- Tabs are used for indentation. Settings keys use `Key: Value` with no semicolon.
- `variables` and `subroutines` map an index (0 to 127) to a name. Indices need not be contiguous. Undeclared slots fall back to default names: global and player variables use `A`..`Z`, `AA`..`DX`, and subroutines use `Sub0`..`Sub127`. See `defaultVarNames` and `defaultSubroutineNames` in https://github.com/Zezombye/overpy/blob/master/src/globalVars.ts. **COMMUNITY**
- Variable and subroutine names are capped at 32 characters. Evidence: OSTW sets `MAX_VARIABLE_NAME_LENGTH = 32` (https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/blob/master/Deltinteger/Deltinteger/Constants.cs). The exported corpus also shows subroutine names truncated at exactly 32 characters (for example `PreparingUltEventHandler_Switchi`). **COMMUNITY**
- Rule names are capped at 128 characters (OSTW `RULE_NAME_MAX_LENGTH = 128`). **COMMUNITY**

### 1.2 Event block

The event block has one to three `;`-terminated lines:

```
event { Ongoing - Global; }
event { Ongoing - Each Player; All; All; }          // team filter; player filter (All / Slot N / hero name)
event { Player Took Damage; Team 2; Reinhardt; }
event { Subroutine; ChooseNewUltimateHero; }
```

- The team filter is `All`, `Team 1` or `Team 2`. The player filter is `All`, `Slot 0`..`Slot 11`, or a hero name such as `Ana` or `Soldier: 76`.
- Observed event types in the corpus: `Ongoing - Global`, `Ongoing - Each Player`, `Player Dealt Damage`, `Player Took Damage`, `Player Died`, `Player Dealt Final Blow`, `Player Earned Elimination`, `Player Dealt Knockback`, `Player Left Match` and `Subroutine`. The in-game list also has `Player Joined Match`, `Player Dealt Healing` and `Player Received Healing` (https://github.com/arxenix/owws-documentation/blob/master/workshop.json). **OFFICIAL** (datamined)

### 1.3 Conditions and actions

- Each condition is one comparison terminated by `;`, of the form `<value> <op> <value>;`, where op is one of `==`, `!=`, `<`, `<=`, `>`, `>=`. The launch article states this (https://overwatch.blizzard.com/en-us/news/22938941). When compiling a boolean expression, OverPy always emits `X == True;`, `X == False;` or `X != False;` (`astToWorkshop.ts`). **OFFICIAL**
- Each action is a statement terminated by `;`. Long lines are wrapped by the exporter with tab continuation. Line breaks inside an expression are insignificant.
- Control flow is a flat list of actions: `If(cond);`, `Else If(cond);`, `Else;`, `End;`, `While(cond);`, `For Global Variable(i, 0, Count Of(Global.list), 1);`, `For Player Variable(Event Player, i, 0, 10, 1);`, `Break;`, `Continue;`, `Abort;`, `Abort If(cond);`, `Loop;`, `Loop If(cond);`, `Skip(n);` and `Skip If(cond, n);`. Every observed form appears in the corpus. **COMMUNITY**

### 1.4 Disabled items and comments

- `disabled` prefixes a rule, a condition or an action: `disabled rule("DEBUG: ...")`, `disabled Wait(2, Ignore Condition);`, `disabled Create HUD Text(...)`. The corpus has 403 such lines. **COMMUNITY**
- Comments on actions and conditions are a bare string literal on the line directly before the item:

  ```
  "The amount of time in seconds a player has to complete their turn."
  Global.SETTING_TURN_TIME_LIMIT = Workshop Setting Integer(...);
  ```

  Comment strings may contain `\n`. OverPy's decompiler notes that consecutive comment strings are concatenated (`workshopToAst.ts`). **COMMUNITY**
- Rule-level comments: none were observed in exported rule headers. **UNVERIFIED** whether, and where, a rule comment is serialized.
- `//` line comments and `/* */` block comments appear to be tolerated on paste. Both compilers emit them: OSTW's `IncludeComments` option writes `// Rule Element Count: N`, and OverPy's `#!debugElementCount` appends `// N elements` to lines. OverPy's decompiler also strips them. Neither appears in game exports. **UNVERIFIED** (not officially documented)

### 1.5 Literals and values

| Kind | Text form | Notes |
|---|---|---|
| Number | `30`, `-1`, `0.950`, `1.500` | Export prints exactly 3 decimals for non-integers. On import, OverPy truncates to 15 decimals ("the workshop does not accept numbers that are too long", `trimNb` in https://github.com/Zezombye/overpy/blob/master/src/utils/compilation.ts). OSTW clamps to ±999999999999999 and formats with up to 10 decimals (`DoubleToWorkshop.cs`). Negative literals are written directly. **COMMUNITY** |
| Boolean / null | `True`, `False`, `Null` | |
| Custom string | `Custom String("Score: {0}", Global.score, Null, Null)` | Trailing `Null` arguments can be omitted: the corpus shows `Custom String("Shuffle")`. |
| Localized string | `String("{0} - {1}", a, b, c)` | Only a fixed, game-supplied set of localized phrases is allowed (OSTW `Constants.Strings`). These strings are translated per viewer. |
| Vector | `Vector(-20.900, 12.500, 7.520)`, or the constants `Up`, `Down`, `Left`, `Right`, `Forward`, `Backward` | Exports may write a zero vector as `Left - Left`. |
| Array | `Array(Hero(Ana), Hero(Echo))`, `Empty Array` | Nested arrays are legal: `Array(Array(Vector(...), Vector(...)), ...)`. |
| Enum constants | `Hero(D.Va)`, `Map(Blizzard World)`, `Color(Orange)`, `Button(Ability 1)`; bare constant arguments such as `Ignore Condition`, `Do Nothing`, `Append To Array`, `Right` | |
| Global variable read | `Global.name` | |
| Player variable read | `Event Player.name`, `Current Array Element.HandSymbols`, `(expr).name` | OverPy parenthesizes arbitrary player expressions. |
| Array index | `Global.list[3]`, `Event Player.x[i]` | This is the infix replacement for `Value In Array`. No standalone `Value In Array(` call appears in the exports (only `Random Value In Array(`). |

### 1.6 Assignment forms

- Plain set: `Global.A = expr;` and `Event Player.A = expr;`. The exports never contain `Set Global Variable(`.
- Set at index: `Global.A[i] = expr;` and `Event Player.A[i] = expr;`. The corpus has 1,153 such lines and no `Set Global Variable At Index(`.
- Arithmetic modify: `Global.A += B;` along with `-=`, `*=`, `/=`, `%=`, `^=`. Also min/max modify (OverPy `min=`/`max=` map to `Modify ... Min/Max`). The C-style table is at https://workshop.codes/wiki/articles/cstyle-syntax-in-the-workshop.
- Array modify still uses the function form: `Modify Global Variable(draftPriorityList, Append To Array, Global.x);`, `Modify Player Variable(Event Player, eligibleHeroSwaps, Remove From Array By Value, Hero Of(Event Player));`, and `Modify Player Variable At Index(Event Player, v, 1, Append To Array, ...)`. Here the variable is a bare name, not `Global.x`.
- The same bare-name form is used by `For Global Variable(i, ...)`, `Chase Global Variable At Rate(DirectionOfPlayTimer, 0, 1.500, Destination and Rate);` and `Stop Chasing Global Variable(x);`.
- Legacy `Global Variable(A)` and `Set Global Variable(A, ...)` forms: the game stopped exporting these when C-style display was introduced (April 2020 PTR / 1.48). **UNVERIFIED** whether paste still accepts them. Emit only the C-style forms.

### 1.7 Infix operators: yes, the text format accepts them

These all appear in exported game text and paste back in: `+ - * / % ^`, `== != < <= > >=`, `&&`, `||`, `!` (prefix, e.g. `If(!Global.SETTING_DEBUG);`), ternary `cond ? a : b` (replaces `If-Then-Else`), and `[ ]` indexing. The corpus counts are 811 `&&` lines, 671 `!=` lines and 246 `^` lines. **COMMUNITY** (observed in exports)

- Precedence: no official table exists. OverPy's emitter uses this order, from lowest to highest: ternary, `||`, `&&`, `!`, comparisons, `+ -`, `* / %`, then `^` and unary minus at the same level (`astOperatorPrecedence` in `globalVars.ts`). To be safe, parenthesize anything ambiguous. **UNVERIFIED** (whether the game's own parser agrees exactly)
- There is no unary negate value. `-x` must be emitted as `-1 * x` or `0 - x`. OverPy's `__negate__.ts` notes "there is no negate function in the workshop". Negative numeric literals are fine.
- The in-game editor UI still shows `And`/`Or` as named values. The symbols only appear in the text form (https://workshop.codes/wiki/articles/how-to-properly-filter-arrays).

### 1.8 Strings and escapes

- Recognized escapes are `\"`, `\\`, `\n` and `\r`. The game accepts unknown escape sequences and keeps them literally (OverPy `unescapeString` in https://github.com/Zezombye/overpy/blob/master/src/utils/strings.ts: "Workshop accepts unknown escape sequences"). OverPy emits only these four escapes, and raw Unicode for everything else (`escapeString`). **COMMUNITY**
- `\n` produces a newline. A string that starts with a newline renders a square glyph, so prefix it with a space (https://workshop.codes/wiki/articles/how-to-use-newlines). **COMMUNITY**
- Text formatting tags such as `<fg00ffffff>`, and texture tags `<TX...>`, are interpreted inside strings (https://workshop.codes/wiki/articles/tx-reference-sheet).
- **Profanity filter**: some substrings in custom strings and in variable or subroutine names are censored or block pasting entirely. OverPy inserts U+00AD soft hyphens into words such as "account", "admin", "blizzard" and country names, and warns about variable names containing certain words (`escapeBadWords` and `checkVarNameForBadWords` in `strings.ts`). Zero-width spaces no longer bypass the filter; they now trigger it. **COMMUNITY**

### 1.9 How the game reformats on paste

- On re-export, the game normalizes indentation to tabs, wraps long lines, prints numbers with 3 decimals, drops redundant parentheses, converts legacy forms to C-style, and reorders settings. Workshop setting categories are now sorted alphabetically (https://workshop.codes/wiki/articles/ow2-workshop-changesbugs). **COMMUNITY**
- Any OverRust round-trip tests must therefore compare the result semantically, not textually.

---

## 2. Hard limits

| Limit | Value | Confidence and source |
|---|---|---|
| Total element count | **32,768** | **COMMUNITY**: OverPy `ELEMENT_LIMIT = 32768` (`globalVars.ts`). Older OSTW docs say "32,000" (https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/wiki/Optimizing), which is a rounded figure. Early OW1 was 20,000. |
| Global variables | 128 (indices 0 to 127) | **COMMUNITY**: OverPy errors with "More than 128 ... variables" (`compiler.ts`); OSTW `NUMBER_OF_VARIABLES = 128`. |
| Player variables | 128 per player | Same sources. |
| Subroutines | 128 (Sub0 to Sub127) | **COMMUNITY**: OverPy "More than 128 subroutines". |
| Array length | 1,000 elements | **COMMUNITY**: OSTW `MAX_ARRAY_LENGTH = 1000`. **UNVERIFIED** whether excess elements are truncated silently or rejected. |
| Custom String literal | 128 characters per literal, max 3 placeholders `{0}{1}{2}` | **COMMUNITY**: OverPy `STR_MAX_LENGTH = 128`, `STR_MAX_ARGS = 3`. workshop.codes says the UI and code field accept up to 128 characters (https://workshop.codes/wiki/articles/custom-string). |
| Runtime string total | 511 bytes (UTF-8) | **COMMUNITY**: workshop.codes states 511 bytes. OSTW uses `MAX_STRING_TOTAL_BYTE_LENGTH = 511`, and OverPy still enforces 511 bytes for translated strings. However, an OverPy comment says "The max total length of 511 bytes got removed" (`globalVars.ts`). Status is **UNVERIFIED**; assume 511 bytes is still the limit. |
| Workshop settings | 128; each name at most 128 characters | **COMMUNITY**: OverPy `createWorkshopSetting.ts`. |
| HUD and in-world text entities | 128 server-wide, shared between HUD text and in-world text. A text visible to "all players" counts once. A text created per player counts once per player. | **COMMUNITY**: https://us.forums.blizzard.com/en/overwatch/t/why-isnt-hud-text-showing-up-is-there-a-limit/520381. The `Text Count` value reports the live count. |
| Effects, beams and icons | **UNVERIFIED**. Reports range from 32 (early) to 64, and a community request to raise it "to 129" implies 128. The `Play More Effects` extension doubles the number of simultaneously *played* effects. The `Entity Count` value reports the live count. | https://us.forums.blizzard.com/en/overwatch/t/ask-us-about-workshop/573441, https://workshop.codes/wiki/articles/workshop-extensions |
| Dummy bots | Count toward the 12-player slot cap. `Spawn More Dummy Bots` adds 12. | **COMMUNITY**: workshop extensions article. |
| Rules | No separate cap was found; the element budget dominates. | **UNVERIFIED** |
| Expression nesting depth | None documented. | **UNVERIFIED** |
| Numbers on import | OverPy avoids constant-folding past ±10,000,000 because "the workshop behaves weirdly with this limit (sometimes it is 100M instead of 10M)" (`NUMBER_LIMIT`). OSTW clamps literals to ±999,999,999,999,999. | **COMMUNITY** / **UNVERIFIED** |
| Minimum wait | 0.016 s | See section 3. |

### 2.1 What counts as an element

From https://workshop.codes/wiki/articles/element-count-calculation, which is adapted from Zezombye's notes; it warns that the costs may have changed since it was written. **COMMUNITY**

- Rule: 1. Condition: 1. Action: 1. Value (default): 1. Literal (default): 1.
- Array: 2. Evaluate Once: 2. Localized `String`: 2. Workshop Setting values: 2.
- Each **top-level** argument of an action or condition costs 1 less than it otherwise would.
- Each *pair* of hero literals anywhere inside a top-level argument adds 1.
- Comments, custom game settings, rule parameters (event, team, player), and **disabled rules, conditions and actions** cost nothing.

OverPy's implementation is the most precise executable model. It is in `astToWorkshop.ts` (https://github.com/Zezombye/overpy/blob/master/src/compiler/astToWorkshop.ts):

| Item | Cost |
|---|---|
| Rule | 1 |
| Generic value or action node | 1 |
| Number literal | 2 |
| Custom String literal text | 1, plus the `Custom String` value itself (1) |
| Localized string text | 2 |
| `Global.` access | 1, plus 1 for the variable reference |
| Player variable access | 1, plus the player expression, plus 1 for the variable reference |
| `Array(...)` and `Evaluate Once` | 1 more than a normal value |

Adjustments in the same file:

- A void action subtracts the number of its arguments.
- A condition costs about 1, with its two top-level operands each discounted by 1.
- A boolean-only slot that cannot take some value (for example `Up`) needs a `First Of(...)` wrapper, which costs +1.
- `Workshop Setting Integer/Real` subtract 3, and `Workshop Setting Combo` subtracts 2.

OSTW models this as `count = 1 + additional`, with action parameters discounted by 1. Its additional cost is +1 for Number, String, Custom String, Array and Evaluate Once, and −3 for Workshop Setting Integer/Real (`Elements.cs` and `Elements.json`).

Practical consequences:
- Each number literal costs about 2 elements, or 1 when it is a direct action or condition argument.
- `Vector(0,0,1)` costs about 8, while the constant `Forward` costs 1 or 2. OSTW reports savings of 12 to 14 elements per vector replaced this way.
- `x[0]` turned into `First Of(x)` saves elements (OSTW reports 4).
- Disabled code is free.

### 2.2 Workshop Extensions point budget

The extensions and their costs, from https://workshop.codes/wiki/articles/workshop-extensions (last updated April 2023). **COMMUNITY**

| Extension | Cost |
|---|---|
| Beam Effects | 2 |
| Beam Sounds | 1 |
| Buff and Debuff Sounds | 2 |
| Buff Status Effects | 2 |
| Debuff Status Effects | 2 |
| Energy Explosion Effects | 4 |
| Explosion Sounds | 2 |
| Kinetic Explosion Effects | 4 |
| Play More Effects (doubles concurrent played effects) | 1 |
| Projectiles (Season 4, 2023) | 4 |
| Spawn More Dummy Bots (+12) | 2 |

Points are earned in two ways: 4 points per disabled player slot, and 16 points for enabling only Workshop maps. The two combine. Whether there is a nonzero base budget is **UNVERIFIED**.

OverPy tracks `areOnlyWorkshopMapsEnabled` during settings compilation. OverRust should compute and validate the budget the same way.

---

## 3. Execution semantics

### 3.1 Tick rate and timing

- The server runs at **62.5 ticks per second (16 ms)** on normal maps. `Wait` durations round **up** to a whole number of ticks: 0.030 becomes 0.032 (2 ticks), and 0.1 becomes 0.112 (7 ticks). Source: https://workshop.codes/wiki/articles/wait. **COMMUNITY**
- The Practice Range runs at roughly one third of that, about 20.8 ticks per second, so test elsewhere (https://workshop.codes/wiki/articles/help-my-server-is-crashing-a-guide-on-how-to-improve-server-stability-for-your-codes). **COMMUNITY**
- The minimum wait is **0.016 s** (OSTW `MINIMUM_WAIT = 0.016`; workshop.codes). The 2019 launch value of 0.25 s is obsolete. Smaller values clamp to one tick.
- Some values, `Position Of` among them, "normally only update every few ticks". `Update Every Frame(value)` forces a per-tick update "for rule conditions as well as reevaluating action parameters", and it "may increase server load". This is in-game help text, quoted in OverPy `values.ts`. **OFFICIAL**

### 3.2 Rules, instances and triggering

From the launch article (https://overwatch.blizzard.com/en-us/news/22938941). **OFFICIAL**

- `Ongoing - Global` has one instance per game. `Ongoing - Each Player` has one instance per player that matches the team and player filter; it lives until the player leaves or the game ends.
- Other event types (damage, death and so on) allow **one instance per player at a time**. Each event occurrence creates an instance that "evaluates Conditions and executes Actions independently".
- **Edge-triggered.** Ongoing rules "check Conditions continuously". Actions run when all conditions first pass, and again each time the condition set goes from failing to passing. While the actions are running, or after they finish with conditions still true, the rule does not re-fire.
- Non-ongoing events check conditions only once, at the moment of the event.
- A rule with no conditions runs as soon as its event occurs.
- Actions run top to bottom. "Every Action except Wait executes and finishes immediately." So an action list is atomic up to the next `Wait` (or the end), within a tick.
- **Restricting at the event level is cheaper than a condition.** Use a hero or slot filter rather than `Hero Of(Event Player) == Hero(X)`. Dan Reed (Blizzard): "restricting at the event level is much less expensive than restricting via a condition" (https://us.forums.blizzard.com/en/overwatch/t/%E2%80%9Cwhy-did-my-server-shut-down%E2%80%9D/456771). A rule with a hero or slot filter also aborts when the player swaps (workshop.codes crash guide).
- Event values available inside rules include `Event Player`, `Attacker`, `Victim`, `Event Damage`, `Event Healing`, `Healer`, `Healee`, `Event Was Critical Hit`, `Event Was Health Pack`, `Event Direction`, `Event Ability` and `Event Was Environment`. These names come from the OverPy function list.
- **Damage rule pitfall**: a `Wait` in a `Player Dealt Damage` or `Player Took Damage` rule drops hits that arrive meanwhile, because each player has only one instance at a time (workshop.codes crash guide). **COMMUNITY**
- **Rule order within a tick**: no official statement covers the order of separate rules that trigger in the same tick. The community belief is list order (top to bottom). **UNVERIFIED**. OverRust should not depend on it; sequence dependent logic inside a single rule.
- **Short-circuiting**: a forum user reports confirming that conditions, `And` and `Or` short-circuit (https://us.forums.blizzard.com/en/overwatch/t/s-for-reevaluation-short-circuiting/554932). The order in which a rule's condition list is evaluated is **UNVERIFIED**. The crash guide recommends putting cheap, rarely changing conditions first, which implies top-to-bottom evaluation with early exit.

### 3.3 Wait behaviours

These are the in-game descriptions of the `Wait` constants, from OverPy `constants.ts`. **OFFICIAL**

- **Ignore Condition**: "The execution of the action list is never interrupted." For non-ongoing events, a new same-player event is ignored while waiting.
- **Abort When False**: "The execution of the action list is aborted if any condition on this rule becomes false."
- **Restart When True**: "The execution of the action list restarts from the first action if the condition list transitions from false to true or if the rule's event occurs again with true conditions."

Quirks:
- `Wait Until(cond, timeout)` may not treat non-zero numbers as truthy. Compare explicitly (`== True`) (OverPy README, `w_wait_until`). **COMMUNITY**
- A condition on a variable that is being chased does not update until the chase finishes. This is an OW2 bug (https://workshop.codes/wiki/articles/ow2-workshop-changesbugs; OverPy `w_ow2_rule_condition_chase`).

### 3.4 Control flow

These descriptions are in-game help text, quoted in OverPy `src/data/actions.ts`. **OFFICIAL**

- `Loop`: "Restarts the action list from the beginning." `Loop If`, `Loop If Condition Is True` and `Loop If Condition Is False` are conditional versions. A loop is only valid if a `Wait` is guaranteed to execute before the restart; otherwise the server is shut down (see 5.2).
- `Abort` and `Abort If`: stop the action list.
- `Skip(n)` and `Skip If(cond, n)`: skip `n` following actions. Both accept 0 (Feb 2020 patch). Skip is the only jump primitive. OverPy builds `goto` from it, with the restriction that "labels must be in the same rule ... and cannot be before it". Skip can only jump forward; backward jumps need `Loop`/`While`.
- `If`, `Else If`, `Else`, `End` and `While` are structured blocks. "If the condition evaluates to false when execution is at the top of the loop, then the loop exits."
- `For Global Variable(var, start, stop, step)` and `For Player Variable(player, var, start, stop, step)`: the variable is set to start, the body runs, step is added, and the loop ends when the variable is at or above stop (https://workshop.codes/wiki/articles/how-to-use-loops). **COMMUNITY**. Behaviour with a negative step is **UNVERIFIED**.
- `Break` and `Continue` act on the innermost loop.
- **Bug**: "`Continue` ... will abort the rule if an `if` is above it". OverPy never emits `Continue`; it uses a forward `Skip` to a label instead (`src/compiler/functions/continue.ts`). **COMMUNITY**
- **Bug**: a `For` loop whose variable appears in any chase action (even in a disabled rule) does not run (OverPy `w_chased_var_in_for`).

### 3.5 Subroutines, Call Subroutine and Start Rule

From in-game help text. **OFFICIAL**

- `Call Subroutine(Name)`: "Pauses execution of the current rule and begins executing a subroutine rule ... When the subroutine rule finishes, the original rule resumes execution. The subroutine will have access to the same contextual values (such as Event Player) as the original rule."
- `Start Rule(Name, If Already Executing)`: "Begins simultaneous execution of a subroutine rule ... Execution of the original rule continues uninterrupted." It sees the same contextual values.
  - `Restart Rule` (the default): "Restart the specified rule with new contextual values (including event player, attacker, victim, etc)."
  - `Do Nothing`: "Allow the rule to finish executing without changing its contextual values."
- "Already executing" is tracked per subroutine per entity: per player for player-context rules, or for the global entity (https://workshop.codes/wiki/articles/start-rule).
- Calling a name that has no subroutine rule is silently ignored.
- Subroutines have **no parameters and no return values**; all communication goes through variables (OverPy README).
- **Event Player inside a subroutine** is the caller's Event Player. If the caller is `Ongoing - Global`, Event Player is unset (null-like). OverPy warns about "calling subroutines with mismatched event variables" (v9.6.9). **COMMUNITY**
- **Recursion**: OSTW supports recursive subroutines by maintaining explicit variable stacks (`recursive` attribute; https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/wiki/Methods,-Macros-and-Subroutines). This implies the native call itself nests and returns correctly, but all variables are shared. Native recursion depth limits are **UNVERIFIED**.
- **Crash bug**: repeatedly using `Start Rule(..., Restart Rule)` on a subroutine that contains a `Wait` eventually crashes the server, even at low server load. It happens after roughly 465 accumulated restarts from a shared pool (OverPy README `w_start_rule_crash`, issue #465). **COMMUNITY**

---

## 4. Number and value semantics

| Topic | Behaviour | Confidence and source |
|---|---|---|
| Float width | Numbers appear to be **32-bit floats** on the server, at least for large magnitudes. A workshop.codes example uses `String Slice` with an end of `999999995904.000`, which is exactly `float32(1e12)` (https://workshop.codes/wiki/articles/how-to-data-compression-with-strings). Client-side values "have low precision" (OverPy `__translatedString__.ts`). | **UNVERIFIED** (strong evidence for f32) |
| Integers | Exact only up to 2^24 (16,777,216) if f32. OverPy avoids folding constants above 10M. | **UNVERIFIED** |
| Display and serialization | Export shows 3 decimals. A forum user reports the workshop's precision is effectively 3 digits when displayed (https://us.forums.blizzard.com/en/overwatch/t/rounding-floats-to-specific-amount-of-decimals-solved/659266). | **COMMUNITY** |
| Division by zero | Returns **0** ("Division by zero results in zero", https://workshop.codes/wiki/articles/divide). OverPy folds `A/0` to `0`, and a vector divided by 0 to `vect(0,0,0)`. | **COMMUNITY** |
| Modulo by zero | Returns **0** (https://workshop.codes/wiki/articles/modulo). | **COMMUNITY** |
| Modulo with negatives | OverPy constant-folds `a % b` as JS `a % abs(b)`: the sign follows the dividend and the divisor's sign is ignored (`__modulo__.ts`). | **UNVERIFIED** in game |
| Power | A negative base to any power gives 0 (OverPy folds `neg ** A -> 0`). `0^A` is 0 and `1^A` is 1. | **COMMUNITY** |
| Square Root of a negative | 0, not NaN (OverPy `sqrt.ts`: "||0 ... in case of NaN"). | **COMMUNITY** |
| Rounding | `Round To Integer(v, Up/Down/To Nearest)`. `Random Integer` rounds real bounds to the nearest integer; both bounds are inclusive. | **OFFICIAL** |
| Truthiness | Truthy: non-zero numbers (positive or negative), non-empty strings (including whitespace-only), non-empty arrays, non-zero vectors. Falsy: 0, Null, False, empty string, empty array, zero vector, uninitialized variables, and **non-null entities** (a player compared `== True` is false!). | **COMMUNITY**: https://workshop.codes/wiki/articles/comparisons-and-truth (generated on patch 2.10, April 2024) |
| Equality quirks | Mixed-type comparisons are **not symmetric** (zero-length string == Null Entity is true, but the reverse is false) and **not transitive**. `False == 0` and `False == Null` are true, yet `False < 0` is also true. A vector compared `== True` tests for a non-zero vector. | **COMMUNITY**, same article |
| Uninitialized variables | Start as the number 0 (**OFFICIAL**, launch article). | |
| Array out of bounds | Indexing returns **0** (https://workshop.codes/wiki/articles/value-in-array; launch article). Negative indices are **UNVERIFIED**, but expect 0. | **OFFICIAL** |
| Scalar to array coercion | A single value passed where an array is expected becomes a one-element array. An array passed where a single value is expected yields its first element, or 0 if empty. | **OFFICIAL**, launch article |
| Nested arrays | Allowed (`Array(Array(...))`, `x[i][j]`) and common in exports. They are **expensive for server load** (crash guide), and `Modify ... At Index` works on one level only. | **COMMUNITY** |
| Value vs reference | Arrays behave as **values**: assignment copies and there is no aliasing. No reference type exists, but entities (players, `Last Created Entity`) are handles. | **UNVERIFIED** (no source contradicts it) |
| Strings in variables | Allowed in OW2. The 2019 restriction "Strings cannot be stored in variables" was lifted. String functions (`String Slice`, `String Length`, `Index Of String Char`, `String Replace`, `String Split`, `String Contains`) exist. | **COMMUNITY** |
| Booleans | `True` and `False` are distinct values but compare equal to 1 and 0. **UNVERIFIED** in detail; consult the comparison table. | |

---

## 5. Server load

### 5.1 Measurements

These are the in-game descriptions, from OverPy `values.ts`. **OFFICIAL**

- `Server Load`: "a percentage representing the CPU load of the current game instance."
- `Server Load Average`: "the average CPU load ... over the last two seconds."
- `Server Load Peak`: "the highest CPU load ... over the last two seconds."
- All three: "As this number approaches or exceeds 100, it becomes increasingly likely that the instance will be shut down because it is consuming too many resources."

Dan Reed (Blizzard) adds that the load includes the base cost of the game, and "the numbers can get up to 50 or higher even with no Workshop logic executing". He advises keeping them below 100 (https://us.forums.blizzard.com/en/overwatch/t/%E2%80%9Cwhy-did-my-server-shut-down%E2%80%9D/456771).

The workshop.codes crash guide describes the value range as 0 to 255. Community anti-crash rules trigger on `Server Load > 230` and recover below 200. **COMMUNITY** (the official "percentage" wording and the 255 ceiling are not reconciled)

### 5.2 Crashes and infinite loops

- There is **no graceful "too many actions" error**. An infinite loop (an endless series of actions on one frame) "will absolutely shut down your instance every time" (Dan Reed). The instance is simply closed for overload. No exact error message was found in any source (**UNVERIFIED**). OverPy warns at compile time about loops without a guaranteed Wait (`w_wait_9999`, among others).
- Other crash causes, from the workshop.codes crash guide:
  - Waitless loops.
  - More than about 20 heavy actions in one rule within one tick.
  - 400 to 500+ active conditions evaluated at **startup**, worse when all of them are under `Ongoing - Global`.
  - Many expensive rules firing on the same tick.
  - Editing large arrays that conditions depend on: a change to one index re-checks every condition referencing that array.
  - Replay and kill-cam snapshots, which cause periodic spikes for the first ~1.5 h.
  - The Inspector recording array changes.
- Dan Reed's costs:
  - "Creating and destroying dummy bots ... is very costly."
  - "Ray casting values are very expensive."
  - "Modifying variables is relatively inexpensive."
  - `Event Player` is nearly free.
- `Start Scaling Player`: "large players placed into complex environments will severely impact server load" (in-game help text). **OFFICIAL**

### 5.3 Optimization techniques

Sources: the crash guide, Dan Reed, and the OSTW and OverPy optimization lists (https://github.com/Zezombye/overpy/issues/238).

1. Call `Disable Inspector Recording` at startup. Per the in-game text, it reduces "your script's server load, particularly when modifying arrays". **OFFICIAL**
2. Filter at the event level (team, slot, hero) instead of conditions. **OFFICIAL** (Dan Reed)
3. Conditions are re-evaluated whenever their inputs change. For checks needed nearly every frame, conditions are cheaper than polling. For known, longer durations, "using a Wait and a Loop is better than using a condition". **OFFICIAL** (Dan Reed)
4. Use sparse polling: move an expensive condition into an `If` inside a loop that waits 0.1 to 0.25 s. The crash guide's example drops from 62.5 checks to 5 checks per second.
5. Order conditions cheap first, and gate expensive ones behind cheap ones that are false at startup.
6. Insert `Wait(0.016, Ignore Condition)` every N iterations (about 20) in heavy loops, and after about 20 heavy actions.
7. De-synchronize per-player work, for example by waiting `Slot Of(Event Player) * 0.016` first. A peak of 255 is worse than a steady 200.
8. Prefer `Mapped Array`, `Filtered Array`, `Sorted Array`, `Is True For Any/All`, `Array Contains` and `Index Of Array Value` with `Current Array Element` and `Current Array Index` over `For` loops. The built-ins are cheaper per item.
9. For **reevaluation**, choose the narrowest option for HUD, effects and in-world text. Reevaluated parameters are evaluated client-side and visible to players (OverPy README). `Evaluate Once(x)` "makes a copy of the provided value", which is useful to freeze parts of a reevaluated expression. **OFFICIAL**. Create one HUD text in an `Ongoing - Global` rule using `Local Player` instead of one per player: this saves both text IDs and server work.
10. Element-count techniques:
    - Replace vector literals with `Up`, `Forward` and the like, or with arithmetic on them.
    - Fold constants.
    - Use `First Of` instead of `[0]`.
    - Pack numeric and vector tables into a single string and decode them at runtime. OverPy `compressed()` and `#!optimizeForSize` do this, and the workshop.codes data-compression article describes it.
    - Convert functions that are called often into subroutines rather than inlining them (OSTW wiki).
    - Use `Value In Array` lookup tables instead of if-chains.

---

## 6. Localization

- The Workshop has **15 text languages**: `en-US`, `de-DE`, `es-ES`, `es-MX`, `fr-FR`, `it-IT`, `ja-JP`, `ko-KR`, `pl-PL`, `pt-BR`, `ru-RU`, `th-TH`, `tr-TR`, `zh-CN` and `zh-TW`. These are the keys of OverPy's datamined tables (`src/data/actions.ts`). **COMMUNITY**
- **Keywords in the pasted text are in the client's text language.** OverPy compiles to a selectable "workshop language". Its README says that if Overwatch's text language is not English and "you are unable to paste the gamemode", you should switch the compile language (https://github.com/Zezombye/overpy#readme, step 10). In other words, English text is not guaranteed to paste into a non-English client. **COMMUNITY**
- In OverPy's datamined tables, roughly 98% of action and value names for `de-DE`, `es-ES`, `it-IT`, `ko-KR`, `pl-PL`, `ru-RU` and `zh-TW` (and most values for `th-TH`) are **identical to the English names**. Only `es-MX`, `fr-FR`, `ja-JP`, `pt-BR`, `tr-TR`, `zh-CN` (and `th-TH` actions) are fully translated. For example, `Wait` is `Esperar` in es-MX, `Attente` in fr-FR, `待機` in ja-JP, `Bekle` in tr-TR and `等待` in zh-CN, but stays `Wait` in de-DE. Measured over OverPy's `actions.ts`/`values.ts` (225 actions and 267 values). **UNVERIFIED** whether this reflects the real game or gaps in the datamine.
- Known locale-specific bugs:
  - In `ja-JP`, "Add" and "Append" have the same name in the Modify Variable operation list. OverPy works around this by emitting `+=` (`astToWorkshop.ts`).
  - Nested `And` sections fail to paste in some languages (https://us.forums.blizzard.com/en/overwatch/t/error-when-pasting-nested-and-sections-in-certain-languages/479868).
  - Simplified Chinese has specific bugs (https://us.forums.blizzard.com/en/overwatch/t/workshop-bug-report/402734).
- Per-viewer runtime translation: localized `String(...)` values translate automatically. Custom strings do not. OverPy's translation system detects each player's language by stringifying a constant (for example `"{0}"` of `Color(White)`) inside **client-side reevaluated** text, because server-side evaluation returns the language of whoever last edited the mode. OverPy README, "Translations".

---

## 7. Quirks and bugs a compiler should work around

| # | Quirk | Workaround | Source |
|---|---|---|---|
| 1 | `Continue` aborts the rule when an `If` precedes it | Lower `continue` to a forward `Skip` | OverPy `continue.ts` |
| 2 | Conditions on a chased variable don't update until the chase ends; `For` loops on a chased variable don't run | Warn; stop the chase before checking | OverPy README; workshop.codes OW2 bugs |
| 3 | `Wait Until` may not treat a non-zero number as truthy | Emit an explicit `== True` / `!= 0` | OverPy README |
| 4 | Repeated `Start Rule(Restart Rule)` on a waiting subroutine crashes after ~465 restarts | Warn; prefer `Do Nothing` or flags | OverPy #465 |
| 5 | No negate value | Emit `-1 * x` or a negative literal | OverPy `__negate__.ts` |
| 6 | Some values (for example vector constants) are not accepted in boolean slots | Wrap in `First Of(...)` (+1 element) | OverPy `astToWorkshop.ts` |
| 7 | Custom String: 128 characters and 3 args per literal; 511 bytes at runtime (status **UNVERIFIED**) | Split into nested `Custom String("...{0}", Custom String(...))` chunks of about 125 characters | workshop.codes Custom String; OverPy `splitCustomString` |
| 8 | Profanity filter on strings and variable or subroutine names | Escape with U+00AD; warn on names | OverPy `strings.ts` |
| 9 | Setting `lobby` data-center preference "Best Available" cannot be pasted | Omit it | OverPy `compiler.ts` |
| 10 | Over-long number literals are rejected | Truncate to 15 decimals; clamp magnitude | OverPy `trimNb` |
| 11 | `Create Projectile` with a non-null owner who leaves becomes a ghost entity that permanently consumes the entity limit | Pass `Null` as the owner where possible | workshop.codes OW2 bugs |
| 12 | `Is Waiting For Players` is false client-side | Mirror it into a global variable | workshop.codes OW2 bugs |
| 13 | Export changes hero `On/Off` to `Enabled/Disabled` (Season 16), and that output doesn't re-import | Emit the accepted spelling | workshop.codes OW2 bugs |
| 14 | Settings that cannot round-trip via text (for example Juno's Glide Boost Duration Scalar, Mizuki's Katashiro Return Duration Scalar, Vendetta's Soaring Slice Distance) | Warn | OverPy `decompilation.ts` |
| 15 | Many hero-specific ability, ammo and cooldown actions silently do nothing for some heroes (`Set Max Ammo` works only for Mizuki and Venture as of Aug 2026; `Set Ability Cooldown` is ignored for several abilities) | Document; optional lint | workshop.codes OW2 bugs |
| 16 | Damage-event rules with `Wait` drop events | Lint | crash guide |
| 17 | Practice Range runs at about 1/3 tick rate | Document for testing | crash guide |
| 18 | Pasting can wrongly report disallowed letters until a new lobby is created; editing large rules in the UI can crash the editor | Document | workshop.codes OW2 bugs |
| 19 | Mixed-type comparison tables are asymmetric | Never fold or optimize mixed-type comparisons; only fold same-type numbers | comparisons-and-truth |

---

## 8. Changes, 2023 to 2026

- **Season 3 (Feb 2023)**: the Workshop editor returned in OW2 (patch notes summarized in search results; https://www.sportskeeda.com/amp/esports/news-overwatch-2-season-3-patch-notes-february-7-new-map-massive-hero-changes).
- **Season 4 (11 Apr 2023)**: new actions `Create Projectile`, `Create Homing Projectile` and `Create Projectile Effect`, plus the **Projectiles** extension (4 points). Source: https://us.forums.blizzard.com/en/overwatch/t/introducing-projectiles-in-workshop/802601 and https://overwatch.blizzard.com/en-us/news/patch-notes/live/2023/4. **OFFICIAL**
- **2023 to 2026**: OverPy's commit history to `src/data/actions.ts` and `values.ts` shows almost no new Workshop actions or values after 2023. Changes since then are mostly new heroes, maps and game-mode settings: for example Juno, Hazard, Freja, Wuyang, Anran, Domina, Emre, Jetpack Cat, Mizuki, Sierra, Shion, D.mon, Grimes and Dr Strange, plus Stadium settings, Practice Range settings, and "huge workshop update" settings for Sojourn ammo in Nov 2025. Source: https://github.com/Zezombye/overpy/commits/master. **COMMUNITY**
- No limit changes were found for 2023 to 2026 (element count, variable counts and text count are unchanged). **UNVERIFIED** (an absence of evidence)
- Text-format changes:
  - Copied game modes now append a **map variant number**; omitting it enables all variants.
  - Workshop setting categories now export alphabetically.
  - Hero settings export On/Off as Enabled/Disabled (Season 16).
  - Source: https://workshop.codes/wiki/articles/ow2-workshop-changesbugs.
- Earlier milestones, for context:
  - Feb 2020 (1.45): subroutines, `If`/`Else`/`While`/`For`/`Break`/`Continue`, and `Skip` accepting 0.
  - April 2020 PTR (1.48): C-style display syntax.
  - Later: `Mapped Array` and `Current Array Index` (https://us.forums.blizzard.com/en/overwatch/t/145-workshop-ptr/455360).

---

## 9. Implications for OverRust compiler design

1. **Emit the canonical modern text form only.** Use `Global.x` / `Event Player.x`, `x[i]`, `=`, `+=`-style compound ops, infix operators, `? :`, `!`, and bare variable names in `Modify ... Variable`, `For ... Variable` and `Chase` actions. Never emit `Set Global Variable(`. Parenthesize generously, because precedence is undocumented.
2. **Treat the element budget as a first-class resource (32,768).**
   - Implement OverPy's counting model exactly, since it is the closest to the game: numbers cost 2, top-level arguments get −1, `Array`/`Evaluate Once` get +1, hero pairs add 1, disabled code is free.
   - Report per-rule and total counts.
   - Calibrate against in-game counts in integration tests.
3. **Size optimizations should be on by default.** Fold constants. Use vector constants (`Up`, `Forward` ...). Use `First Of` for `[0]`. Omit trailing `Null` arguments. Dedupe repeated code into subroutines. Offer string-packed lookup tables for large constant arrays.
4. **Validate the hard limits at compile time.**
   - 128 global variables, 128 player variables and 128 subroutines.
   - Names of at most 32 characters, using a legal character set.
   - Rule names of at most 128 characters.
   - Custom String: 128 characters and 3 placeholders per literal, auto-split. Warn above 511 UTF-8 bytes.
   - Constant arrays of at most 1,000 elements.
   - 128 workshop settings.
   - The extension point budget.
5. **Minimize conditions.** They are re-evaluated when their inputs change (effectively every tick for many values) and are the main cause of startup crashes.
   - Push hero, team and slot checks into the event filter.
   - Order conditions cheap first and rarely-true first.
   - Warn when a large number of conditions is active at startup, or when many rules share an identical first condition.
6. **Every loop must yield.** Statically prove that a `Wait` (at least 0.016 s) runs on every path before a `Loop`, `Loop If` or `While` back-edge, or insert one. Make unbounded waitless loops a hard error, since the server is simply killed. Optionally batch: one `Wait(0.016)` every N iterations.
7. **Model time in ticks** (62.5 Hz, 16 ms). Round waits up to tick multiples in the type checker. Treat `wait(0)` as one tick.
8. **Lower control flow conservatively.** Never emit `Continue`; use a forward `Skip` to an end label. `Skip` is forward-only and counts actions, so the emitter must compute skip distances over the final *emitted* action list, after all lowering. Whether `disabled` actions count toward a `Skip` distance is **UNVERIFIED**; avoid emitting disabled actions inside skip ranges. Comment strings attach to an action and are not actions.
9. **Subroutines have no parameters, returns or locals.** Compile functions to subroutines with argument and return slots in variables.
   - Recursion needs explicit stacks, as in OSTW.
   - Track the caller's event context: Event Player is invalid when called from `Ongoing - Global`.
   - Choose `Call Subroutine` (synchronous) versus `Start Rule` (async, with `Restart`/`Do Nothing`) deliberately.
   - Warn about `Restart Rule` used on subroutines that contain `Wait`.
10. **Use Workshop number semantics in constant folding.**
    - Division and modulo by zero give 0.
    - Modulo sign follows the dividend (unverified).
    - A negative base raised to a power gives 0, and sqrt of a negative gives 0.
    - Use f32-like precision. Avoid folding results whose magnitude exceeds about 10⁷.
    - Never fold mixed-type comparisons (asymmetric, non-transitive truthiness). Entities are falsy, so lower `if player:` to `!= Null`.
    - Out-of-bounds indexing gives 0.
11. **Make reevaluation explicit in the IR.** HUD, effect and text parameters are reevaluated client-side. Let the language express the `Evaluate Once` boundary and choose the minimal reevaluation flag set. Warn about per-player HUD creation that multiplies text IDs (128 server-wide).
12. **Handle localization.**
    - Keep a keyword table per locale (15 locales). Generate it from OverPy's datamined data or an equivalent DataTool extraction.
    - Default to `en-US`, and expose `--workshop-language`.
    - Apply the known locale workarounds (for example `ja-JP` Add/Append).
    - Provide a runtime translation scheme only via client-side reevaluated text.
13. **Escape strings with exactly `\" \\ \n \r`.** Escape profanity-filter hits with U+00AD. Warn on censored identifiers. Never emit a string that starts with `\n`.
14. **Treat the decompiler and round-trip as a test oracle.** Parse real exports (OverPy's corpus is a good fixture source) and compare semantically, since the game re-formats numbers, wrapping and settings order.
15. **Lint for known game bugs** (section 7): chased-variable conditions, damage-rule waits, projectile owners, hero-specific no-op actions, and `Wait Until` with non-boolean conditions.
16. **Server-load aids.**
    - Emit `Disable Inspector Recording` in release builds by default.
    - Optionally inject a load-guard rule that scales slow motion when Server Load passes a threshold.
    - Optionally stagger per-player startup work by slot.
