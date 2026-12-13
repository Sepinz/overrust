"""Live arguments: what a HUD, an effect or a chase reads again must be the player's own.

The expected result: every caller is a player rule, so a subroutine's parameters and locals are one set
per player (docs/language.md, "Functions"), and a live argument reads them for as long as the text or the
chase lives ("Arguments that keep evaluating"). Read off the text for every action, and off the final
value of a chase, which follows its destination, in the simulator."""

import random

import gen
import lang
from c_equivalence import still
from core import Case, Finding, command_of, compile_files, pick_flags
from tool import Work, simulate

CHASES = ["    chase_player_var_at_rate(event_player(), seen, {e}, 1000, ChaseRateReevaluation::DestinationAndRate);",
          "    chase_player_var_over_time(event_player(), seen, {e}, 0.5, "
          "ChaseTimeReevaluation::DestinationAndDuration);"]
SHOWS = ["    create_hud_text(visible_to: event_player(), header: {e}, location: HudLocation::Left, "
         "reevaluation: HudReevaluation::VisibleToAndString);",
         "    create_in_world_text(visible_to: event_player(), header: format!(\"{{}} of {{}}\", {e}, total), "
         "position: vector(0, 1, 0), reevaluation: InWorldTextReevaluation::VisibleToPositionAndString);",
         "    create_effect(visible_to: event_player(), color: Color::Red, position: vector({e}, 0, 0), "
         "radius: {e}, reevaluation: EffectReevaluation::VisibleToPositionAndRadius);"]
NEEDS = ("n", "m", "k")


def cases(ctx, seeds, start=0):
    for seed in range(start, start + seeds):
        yield Case("live", f"{seed}", lambda c, s=seed: run(c, s))


def program(seed):
    """(files, declared names, whether a caller's chase has a known end)."""
    r = random.Random(f"live/{seed}")
    w = lang.Writer([])
    k = r.choice([("bin", "+", ("bin", "*", ("v", "n"), ("n", 3)), ("v", "m")),
                  ("bin", "+", ("v", "n"), ("bin", "*", ("v", "m"), ("n", 2)))])
    e = r.choice([("v", "n"), ("v", "k"), ("bin", "+", ("v", "k"), ("v", "n")), ("bin", "*", ("v", "m"), ("v", "k"))])
    loop = r.random() < 0.4
    body = [f"    let mut k = {w.expr(k)};"]
    if loop:
        body += ["    for i in 0..n {", "        k += i;", "    }"]
    if r.random() < 0.4:
        body.append("    wait(0.1);")
    shows = [r.choice(SHOWS).format(e=w.expr(e)) for _ in range(r.randint(1, 2))]
    acts = [*shows, r.choice(CHASES).format(e=w.expr(e))]
    r.shuffle(acts)
    kind = r.choice(["free", "free", "assoc", "method", "player"])
    attr = "#[subroutine(player)]" if kind == "player" else "#[subroutine]"
    if r.random() < 0.15:
        attr = "// inlined"
    params = {"method": "self, m: Number"}.get(kind, "n: Number, m: Number")
    if kind == "method":
        body = [x.replace("n *", "self.v *").replace("(n ", "(self.v ").replace("0..n ", "0..self.v ") for x in body]
        acts = [x.replace(", n,", ", self.v,").replace(": n,", ": self.v,").replace("+ n)", "+ self.v)")
                .replace("vector(n,", "vector(self.v,").replace("{}\", n", "{}\", self.v") for x in acts]
    fn = [attr, f"fn show({params}) {{", *body, *acts, "}"]
    inside = kind in ("assoc", "method")
    call = {"assoc": "S::show({a}, {b})", "method": "(S {{ v: {a} }}).show({b})"}.get(kind, "show({a}, {b})")
    via = r.choice(["direct", "helper", "subroutine", "default"])
    extra = []
    if via == "helper":
        extra = ["fn via(a: Number, b: Number) {", "    " + call.format(a="a", b="b") + ";", "}"]
    elif via == "subroutine":
        extra = ["#[subroutine]", "fn via(a: Number, b: Number) {", "    " + call.format(a="a", b="b") + ";", "}"]
    elif via == "default" and not inside:
        fn[1] = fn[1].replace("m: Number", "m: Number = 2")
        call = "show({a})"
    target = "via({a}, {b})" if extra else call
    b = 2 if via == "default" and not inside else r.randint(0, 3)
    event = r.choice(["each_player", "each_player", "joined"])
    out = ["struct S { v: Number } //!", "global ready: Number; //!", "global total: Number;",
           "player seen: Number; //!", "global ok: Number; //!", "global bad: Number; //!", "global got: Number; //!"]
    out += (["impl S {", *fn, "}"] if inside else fn) + extra
    when = " when ready == 1" if event == "each_player" else ""
    out += [f'rule "show" on {event}(team: All, player: All){when} {{ //!',
            f"    {target.format(a=gen.ME + ' + 1', b=b)};", "} //!"]
    if r.random() < 0.6 and kind != "player":
        out += ['rule "left" on left(team: All, player: All) {', f"    {target.format(a=9, b=3)};", "}"]
    want = []
    for me in range(gen.SEATS):
        env = {"n": me + 1, "m": b}
        ev = lang.Eval([], {})
        env["k"] = ev.expr(k, env) + (sum(range(me + 1)) if loop else 0)
        want.append(ev.expr(e, env))
    out += ['rule "look" on each_player(team: All, player: All) when ready == 2 { //!', f"    let me = {gen.ME}; //!",
            f"    if seen == {want}[me] {{ //!", "        ok += 1; //!", "    } else { //!", "        bad += 1; //!",
            "        got = seen; //!", "    } //!", "} //!", 'rule "driver" { //!', "    wait(2); //!",
            "    create_dummy_bot(Hero::Ana, Team::Team1, 4, vector(0, 0, 0), vector(0, 0, 1)); //!",
            "    wait(2); //!", "    ready = 1; //!", "    wait(3); //!", "    destroy_dummy_bot(Team::Team1, 4); //!",
            "    wait(2); //!", "    ready = 2; //!", "} //!"]
    return {"main.ovr": "\n".join(out) + "\n"}, gen.declared(out)


def run(ctx, seed):
    files, declared = program(seed)
    flags = pick_flags(seed)
    with Work(files) as w:
        ow, refused = compile_files(ctx, w, flags)
        if refused:
            return [refused]
        found = still(ctx, declared, files, ow, flags)
        values, r, _ = simulate(ctx.sim, w.path, ow, 11)
    if values is None:
        return [*found, Finding("simulate", "the simulator gave no values", r.err[:300], files, command_of(r))]
    ctx.count("live programs run")
    if values["bad"] or values["ok"] != 4:
        found.append(Finding("live value", "a chase follows another player's value",
                             f"{values['ok']} of 4 players right, the last wrong one saw {values['got']}", files,
                             f"overrust compile main.ovr {' '.join(flags)} -o run.ow && overrust simulate run.ow "
                             "--no-opt --seconds 11 --scenario bots", ow))
    return found
