"""Black-box programs aimed at the seven surviving M3-a mutants (Session 1's review of 4e1dd196).

Each case is (kind, text, expectation). Expectations are about the size build only:
  subs_eq / subs_gt: the number of subroutines the size build uses (`stats`);
  within: the size build's work in the budget's window is within W_ref + max(0.6% W_ref, 1);
  same: `compare` finds the two builds alike.
Every case also requires `same` and `within`. The target mutant is in the name.

m6   cold added calls cost nothing            -> a shared function called only on paths no run reaches must
                                                 not be taken when its cold price exceeds the floor
m8   no cut-back after an over-budget attempt -> `within` on a program whose full outlining is over the cap
m9   fixed_layout dropped from the sites      -> a Skip If over a sequence two other rules share
m12  worlds equality dropped (for_outlining)  -> `within` and `same` on a program that clips in one scenario
m13  cold parameter writes not charged        -> calls alone fit the cap, calls and parameter writes do not
m15  FLOOR removed                            -> a nearly idle program still shares a sequence run once
m16  shape lookup = first entry               -> a hot sequence in a long rule after a short cold one
"""

import cases as C


def _bg(n):
    """A background rule doing about n x 60 units a second in each scenario (W_ref's size)."""
    return f"""
global bgv: Number = 0;
rule "Background" {{
    for i in 0..{n} {{ bgv += 1; }}
    wait(0.016);
    r#loop();
}}
"""


def _never():
    return "global never: Number = 0;\n"


FN3 = """
global acc: Number = 0;
global out: Array<Number> = [0, 0, 0, 0];
fn work3(a: Number, b: Number, c: Number) {
    acc += a * b;
    out[0] = out[0] + c;
    out[1] = out[1] + a;
    out[2] = max(out[2], b);
    out[3] = out[3] + a * c;
    acc = acc + out[0] - out[1];
}
"""


def cases():
    c = {}
    # m6: two call sites behind a condition no scenario makes true; W_ref about 0 so the cap is W_ref + 1.
    # Cold price: 2 calls + 6 parameter writes a second, over the floor: F2 must refuse (0 subroutines).
    c["m6-cold-calls-priced"] = ("ovr", _never() + FN3 + """
global g: Array<Number> = [1, 2, 3, 4, 5, 6];
rule "A" when never == 1 { work3(g[0], g[1], g[2]); }
rule "B" when never == 2 { work3(g[3], g[4], g[5]); }
rule "R" { wait(1); small_message(all_players(), format!("{}", acc)); }
""", {"no_call": "work3"})
    # m6b: the same with a function of no parameters, so only the calls' own cold price stands between the
    # build and the floor: 2 cold calls (2 units) over a cap of W_ref + 1.
    c["m6b-cold-calls-no-params"] = ("ovr", _never() + """
global acc: Number = 0;
global out: Array<Number> = [0, 0, 0, 0];
global g: Array<Number> = [1, 2, 3, 4, 5, 6];
fn bump() {
    acc += g[0] * g[1];
    out[0] = out[0] + g[2];
    out[1] = out[1] + g[0];
    out[2] = max(out[2], g[1]);
    out[3] = out[3] + g[0] * g[2];
    acc = acc + out[0] - out[1];
}
rule "A" when never == 1 { bump(); }
rule "B" when never == 2 { bump(); }
rule "R" { wait(1); small_message(all_players(), format!("{}", acc)); }
""", {"subs_eq": 0})
    # m6c: a large body (24 statements) at 4 call sites no scenario reaches: made a subroutine it saves many
    # elements, and its only price is 4 cold calls (4 units) over a cap of W_ref + 1. Refused unless cold calls
    # are free.
    c["m6c-cold-calls-large-body"] = ("ovr", _never() + """
global out: Array<Number> = [0, 0, 0, 0];
global g: Array<Number> = [1, 2, 3, 4, 5, 6];
fn bulk() {
    out[0] = out[0] + g[0] * 2;
    out[1] = out[1] + g[1] * 3;
    out[2] = out[2] + g[2] * 4;
    out[3] = out[3] + g[3] * 5;
    out[0] = out[0] + g[4] * 6;
    out[1] = out[1] + g[5] * 7;
    out[2] = out[2] + g[0] * 8;
    out[3] = out[3] + g[1] * 9;
    out[0] = out[0] + g[2] * 10;
    out[1] = out[1] + g[3] * 11;
    out[2] = out[2] + g[4] * 12;
    out[3] = out[3] + g[5] * 13;
    out[0] = out[0] + g[0] * 14;
    out[1] = out[1] + g[1] * 15;
    out[2] = out[2] + g[2] * 16;
    out[3] = out[3] + g[3] * 17;
    out[0] = out[0] + g[4] * 18;
    out[1] = out[1] + g[5] * 19;
    out[2] = out[2] + g[0] * 20;
    out[3] = out[3] + g[1] * 21;
    out[0] = out[0] + g[2] * 22;
    out[1] = out[1] + g[3] * 23;
    out[2] = out[2] + g[4] * 24;
    out[3] = out[3] + g[5] * 25;
}
rule "A" when never == 1 { bulk(); }
rule "B" when never == 2 { bulk(); }
rule "C" when never == 3 { bulk(); }
rule "D" when never == 4 { bulk(); }
rule "R" { wait(1); small_message(all_players(), format!("{}", out[0])); }
""", {"subs_eq": 0})
    # m13: W_ref about 3 x 60 x 25 units, so 0.6% is about 27: two cold calls (2 units) fit, with their
    # parameter writes counted at one unit or more each per call... tuned so that calls alone fit and calls
    # with writes do not. Expectation: refused (0 subroutines).
    c["m13-cold-params-priced"] = ("ovr", _never() + 'global bgv: Number = 0;\nrule "Background" { bgv += 1; wait(0.016); r#loop(); }\n' + FN3.replace("work3(a: Number, b: Number, c: Number)",
                                   "work3(a: Number, b: Number, c: Number)") + """
global g: Array<Number> = [1, 2, 3, 4, 5, 6];
rule "A" when never == 1 { work3(g[0], g[1], g[2]); }
rule "B" when never == 2 { work3(g[3], g[4], g[5]); }
rule "R" { wait(1); small_message(all_players(), format!("{}", acc)); }
""", {"no_call": "work3"})
    # m15: a nearly idle program; a 7-action sequence in three rules each run once. Spent well under one unit
    # a second, so with the floor it is outlined; without it the cap is W_ref x 1.006 and nothing is.
    seq = [C.log(7), "Global.a += 1;", "Global.b += Global.a;", C.log("Global.b"), "Global.c += 2;",
           C.log("Global.c"), "Global.n += Global.c;"]
    c["m15-floor"] = ("ow", C.program([], [C.rule(f"r{i}", [f"Wait({0.1 * (i + 1)}, Ignore Condition);"] + seq)
                                          for i in range(3)]), {"subs_gt": 0})
    # m9: the same sequence in two plain rules and in a rule with a Skip If over it. Outlining the fixed rule's
    # copy would turn 7 actions into 1 and the Skip would pass over the actions after it.
    c["m9-fixed-site"] = ("ow", C.program([], [
        C.rule("r0", ["Wait(0.1, Ignore Condition);"] + seq),
        C.rule("r1", ["Wait(0.2, Ignore Condition);"] + seq),
        C.rule("fixed", ["Wait(0.3, Ignore Condition);", "Skip If(Global.m == 0, 2);"] + seq
               + [C.log(91), C.log(92), C.log(93)]),
    ]), {})
    # m8: the same sequence in 12 rules, each looping every tick (hot), with a background large enough that
    # some but not all of them fit the cap: the build must be within it.
    hot = [C.rule(f"h{i}", seq[1:3] + seq[4:5] + ["Global.n += 1;", "Global.t += Global.n;",
                                                    "Wait(0.016, Ignore Condition);", "Loop;"]) for i in range(12)]
    bg = C.rule("bg", ["For Global Variable(m, 0, 60, 1);", "Global.t += 1;", "End;",
                       "Wait(0.016, Ignore Condition);", "Loop;"])
    c["m8-cut-back"] = ("ow", C.program([], hot + [bg]), {})
    # m16: a short rule with a cold copy first, then long rules with hot copies.
    long_pre = [f"Global.t += {k};" for k in range(15)]
    c["m16-shape"] = ("ow", C.program([], [
        C.rule("short", ["Abort If(Global.m == 0);"] + seq[1:6]),
        C.rule("long1", long_pre + seq[1:6] + ["Wait(0.016, Ignore Condition);", "Loop;"]),
        C.rule("long2", long_pre[:7] + seq[1:6] + ["Wait(0.016, Ignore Condition);", "Loop;"]),
    ]), {})
    # m12: a loop without a wait in a rule that runs only with many players clips some scenarios.
    c["m12-clip-one-world"] = ("ovr", """
global a: Number = 0;
global b: Number = 0;
global log: Array<Number> = [];
fn three(k: Number) { a += k; b += a * k; log = log.append_to_array(b); }
rule "Each" on each_player(team: All, player: All) when slot_of(event_player()) > 4 {
    let mut i = 0;
    while i < 100000 { i += 1; }
}
rule "A" { three(1); three(2); }
rule "B" { wait(0.1); three(3); three(4); }
""", {})
    return c
