# Server-load optimisations (v0.9)

v0.9's passes make the game do less work for the same behaviour. Each is
an `--experimental` flag until its game assumption is checked in game
(`verify/`) and the load harness shows a saving on the game's own load
reading: until then, what each pass saves is not known, only what it
does. `overrust --experimental help` lists the flags with what each still
waits on. The plan is [design/v0.9-optimisation.md](design/v0.9-optimisation.md).

Every pass runs on the final program, before profiling and hoisting, and
leaves the simulated behaviour unchanged: the differential tests and the
generated server-load programs (`tests/serverload_patterns.rs`) run each
flag, and `tests/serverload_rewrites.rs` has programs each pass must
rewrite and near misses it must leave alone. None changes when anything
happens.

## `living-players` (O9)

A filter of `All Players` on one of these exact predicates becomes the
built-in list; a `Count Of` around it becomes the `Number Of` value:

| `Filtered Array(All Players(t), ...)` | becomes |
|---|---|
| `Is Alive(Current Array Element)` | `All Living Players(t)` |
| `Is Dead(Current Array Element)` | `All Dead Players(t)` |
| `Is On Objective(Current Array Element)` | `All Players On Objective(t)` |
| `Not(Is On Objective(Current Array Element))` | `All Players Not On Objective(t)` |
| `Hero Of(Current Array Element) == Hero(h)` | `Players On Hero(Hero(h), t)` |

```
before: Count Of(Filtered Array(All Players(Team 1), Is Alive(Current Array Element)))
after:  Number of Living Players(Team 1)
```

`!is_dead(p)` reaches the pass as `Is Alive` (the fold, check A9). Any
other predicate, or one combined with another test, keeps its filter.
Assumes the built-in list holds the same players in the same order (A26;
the `Number Of` values count their lists, A12). The simulator models both
sides from the same player state, `Is On Objective` included (a
pseudo-random choice per player and tick that all four on-objective
values share).

## `inspector-off` (O10)

`Disable Inspector Recording` runs first: as the first action of the
first rule when that is an `Ongoing - Global` rule with no condition, no
`Loop` and no `Skip`, otherwise in a new first rule.

```
before: rule("OverRust: initialize globals") { ... actions { Global.a = 0; ... } }
after:  rule("OverRust: initialize globals") { ... actions { Disable Inspector Recording; Global.a = 0; ... } }
```

Not applied to a program that mentions `Enable Inspector Recording`,
`Disable Inspector Recording` or `Log To Inspector` (with recording off
its logs may be lost), to test builds, or where the added rule
would pass the element limit. The Inspector is an editor tool, so players
see no difference; the simulator does not count the two recording
actions as effects. The in-game help says recording costs load; that is
load experiment O10.

## `loop-builtins` (O6)

A `For` loop from 0 to `Count Of(A)` by 1, whose body reads the array only
as `A[i]`, becomes an array value. The variable it builds must be set just
before the loop (with only assignments to other variables in between):

| before | after |
|---|---|
| `t = []`, then `if c(A[i]) { t.push(A[i]) }` | `t = Filtered Array(A, c(CAE))` |
| `t = []`, then `t.push(f(A[i]))` | `t = Mapped Array(A, f(CAE))` |
| `t = 0`, then `if c(A[i]) { t += 1 }` | `t = Count Of(Filtered Array(A, c(CAE)))` |
| `t = false`, then `if c(A[i]) { t = true; break? }` | `t = Is True For Any(A, c(CAE))` |
| `t = true`, then `if c(A[i]) { t = false; break? }` | `t = Is True For All(A, Not(c(CAE)))` |

```
before: Global.n = 0;
        For Global Variable(_tmp0, 0, Count Of(Global.nums), 1);
            If(Global.nums[Global._tmp0] > 2);
                Global.n += 1;
            End;
        End;
after:  Global.n = Count Of(Filtered Array(Global.nums, Current Array Element > 2));
```

What the rewrite relies on, all checked by the compiler:

* no wait or call in the loop, so it runs within one tick as the value
  does;
* `A`, `c` and `f` draw no random value, use no lambda and read neither
  the loop variable (but through `A[i]`) nor `t`, and the body writes
  only `t`: each element is tested once, in order, with the same values;
* `A` is an array of non-array values (an array element would be
  appended as its elements, but kept whole by `Filtered Array`), and
  `f(A[i])` is not an array: known from the catalog's types, from the
  statement that set `A` just before the loop, or for a global that every
  write in the program keeps such an array and the first rule sets first;
* the loop variable ends as the loop left it: set to the count after the
  value, unless it is a compiler temporary nothing reads after a loop
  (only then is a loop with a `break` rewritten);
* no `Skip` in the rule (its jumps count actions).

Left as loops: searches that keep an index (`Index Of Array Value` is
not known to compare as `==` does), any other statement in the body,
other bounds or steps, and arrays of unknown type (most variables of
Workshop and OverPy input). The saving is load experiment O6.

## `operand-order` (O2)

A chain of `&&` or `||` whose operands are all Bools and draw no random
value is reordered cheapest first, by a static estimate (values
evaluated, more for raycasts, nearest-walkable and player searches, the
player lists and distances, and a lambda's body counted for 8 elements).
Equal estimates keep their order. This applies inside actions, `If` and
`While` conditions and inside rule conditions.

```
before: If(Is True For Any(All Players(All Teams), Is Alive(Current Array Element)) && Global.k == 1)
after:  If(Global.k == 1 && Is True For Any(All Players(All Teams), Is Alive(Current Array Element)))
```

For Bools both operators give the same result in any order, whatever the
game returns for other types (check B5, which is why an operand not known
to be a Bool keeps its place); a random operand keeps its place because
the order decides which draw it gets. The saving assumes the game stops
at the first decisive operand inside values (check A21); without it the
order is harmless.
