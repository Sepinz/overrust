"""Adversarial programs for `--goal size`'s work budget (M3-a, src/budget.rs).

The budget simulates each program 60 s in the default scenarios (skirmish, full, brawl) and bounds the size
build's work by W_ref + max(0.6% W_ref, 1) units a second, summed over the scenarios. These cases aim at what
that measurement cannot see or does not add up:

* delayed work: a shared path that starts after the 60 s window (priced as one run a second), or just before
  it ends (priced by the few runs it had);
* work that changes without a new subroutine call (the final build is then not simulated);
* counted jumps and disabled actions next to code the passes move;
* resource limits (128 subroutines, variables) and compilation scaling.

Each value is (kind, text) with kind "ovr" or "ow". Behaviour is judged by `compare` only; no game behaviour is
assumed.
"""

import cases as C  # the Workshop-text helpers of the first set

# A background load so that 0.6% of the reference is large enough for cold calls to pass the budget.
BASE = """
global bg: Array<Number> = [];
global bsum: Number = 0;
global ticker: Number = 0;
global phase: Number = 0;
rule "Fill" { for i in 0..120 { bg = bg.append_to_array(i); } }
rule "Background" {
    wait(0.1);
    bsum = 0;
    for i in 0..bg.len() { bsum += bg[i] * 2 + 1; }
    wait(0.016);
    r#loop();
}
rule "Ticker" { ticker += 1; phase = 1 - phase; wait(0.016); r#loop(); }
"""

SHARED_FN = """
global out: Array<Number> = [0, 0, 0, 0, 0, 0, 0, 0];
global acc: Number = 0;
fn work(k: Number) {
    acc += k;
    out[0] = out[0] + k * 2;
    out[1] = out[1] + k * 3;
    out[2] = out[2] + k * 5;
    out[3] = out[3] + k * 7;
    out[4] = max(out[4], k);
    out[5] = min(out[5], k);
    out[6] = out[6] + abs(k - 3);
}
"""


def _gated_callers(n, gate):
    """n rules that each fire every other tick once total_time_elapsed() > gate, calling work(k) once (no loop)."""
    rs = []
    for k in range(n):
        rs.append(f'rule "Caller {k}" when total_time_elapsed() > {gate} && phase == 1 {{\n'
                  f"    work({k + 1});\n}}\n")
    return "".join(rs)


def _report():
    return ('rule "Report" { wait(200); small_message(all_players(), format!("acc {}", acc)); }\n')


def cases():
    c = {}
    # D1: the shared function's callers start at 61 s, after the window: priced as cold (one run a second).
    c["delay-after-window"] = ("ovr", BASE + SHARED_FN + _gated_callers(30, 61) + _report())
    # D2: the same callers start at 59.5 s: entered in the window, priced by the few runs they had.
    c["delay-end-of-window"] = ("ovr", BASE + SHARED_FN + _gated_callers(30, 59.5) + _report())
    # D3: control: callers hot from the start; the budget sees them.
    c["delay-control-hot"] = ("ovr", BASE + SHARED_FN + _gated_callers(30, 0.5) + _report())
    # D4: delayed by a wait in the caller rather than a condition.
    waits = "".join(f'rule "W{k}" {{ wait(61); work({k + 1}); }}\n' for k in range(30))
    c["delay-wait-once"] = ("ovr", BASE + SHARED_FN + waits + _report())

    # N1 (Workshop text): a subroutine called once from a hot rule, with an Abort If in the middle: inline-subs
    # rewrites it as If(Not c) ... End. Work may change with no call added.
    hot = [C.log(0) if False else "Global.n += 1;", "Call Subroutine(s);", "Wait(0.016, Ignore Condition);",
           "Loop;"]
    c["inline-abortif-hot"] = ("ow", C.program(["s"], [
        C.sub("s", ["Global.a += 1;", "Abort If(Global.a < 0);", "Global.b += 1;", "Global.c += Global.b;"]),
        C.rule("hot", hot),
        C.rule("report", ["Wait(100, Ignore Condition);", C.log("Global.c")]),
    ]))
    # N2: the size forms (If of one action as Skip If, number literals as Bools) in a hot loop: no call added.
    c["size-forms-hot"] = ("ovr", """
global a: Number = 0;
global b: Number = 0;
global v: Number = 0;
rule "Hot" {
    for i in 0..40 {
        if a < 5 { b += 1; }
        if a != 3 { v = vector(i, 0, 1).x; }
    }
    a = (a + 1) % 9;
    wait(0.016);
    r#loop();
}
rule "Report" { wait(100); small_message(all_players(), format!("{} {}", b, v)); }
""")

    # J1 (Workshop text): a disabled Skip in the caller; the subroutine called once must not be inlined.
    c["disabled-skip-caller"] = ("ow", C.program(["s"], [
        C.sub("s", [C.log(1), C.log(2)]),
        C.rule("caller", ["disabled Skip(1);", "Call Subroutine(s);", C.log(3), C.log(4)]),
    ]))
    # J2: a bare Else in the subroutine called once.
    c["else-in-sub"] = ("ow", C.program(["s"], [
        C.sub("s", ["If(Global.a == 0);", C.log(1), "Else;", C.log(2), "End;", C.log(3)]),
        C.rule("caller", ["Call Subroutine(s);", C.log(4)]),
    ]))
    # J3: skip_if in a function called twice (F2 must refuse) and in a caller of a shared function.
    c["skipif-fn-and-caller"] = ("ovr", """
global a: Number = 0;
global log: Array<Number> = [];
fn jumpy(k: Number) { log = log.append_to_array(k); skip_if(a == 0, 1); log = log.append_to_array(k + 100); log = log.append_to_array(k + 200); }
fn plain(k: Number) { log = log.append_to_array(k * 10); log = log.append_to_array(k * 11); log = log.append_to_array(k * 12); }
rule "A" { jumpy(1); plain(1); }
rule "B" { wait(0.1); a = 1; jumpy(2); skip_if(a == 1, 1); plain(2); plain(3); }
rule "C" { wait(0.2); plain(4); }
rule "Report" { wait(1); small_message(all_players(), format!("{}", log)); }
""")

    # X1: a subroutine called once enabled and once from a disabled action.
    c["disabled-call-of-single"] = ("ow", C.program(["s"], [
        C.sub("s", [C.log(1), C.log(2)]),
        C.rule("caller", ["Call Subroutine(s);", C.log(3)]),
        C.rule("other", ["Wait(0.1, Ignore Condition);", "disabled Call Subroutine(s);", C.log(4)]),
    ]))
    # X2: the only enabled call is in a rule; a disabled rule also calls it.
    c["disabled-rule-calls-single"] = ("ow", C.program(["s"], [
        C.sub("s", [C.log(1), C.log(2)]),
        C.rule("caller", ["Call Subroutine(s);", C.log(3)]),
        "disabled " + C.rule("off", ["Call Subroutine(s);", C.log(5)]),
    ]))
    # X3: a disabled Abort inside a subroutine called once.
    c["disabled-abort-in-sub"] = ("ow", C.program(["s"], [
        C.sub("s", [C.log(1), "disabled Abort;", C.log(2)]),
        C.rule("caller", ["Call Subroutine(s);", C.log(3)]),
    ]))
    # X4: a repeated sequence holding a disabled action, in three rules (an outlining candidate).
    seq = [C.log(7), "Global.a += 1;", "disabled Global.a += 100;", "Global.b += Global.a;", C.log("Global.b"),
           "Global.c += 2;", C.log("Global.c")]
    c["disabled-in-repeated-seq"] = ("ow", C.program([], [
        C.rule(f"r{i}", [f"Wait({0.1 * i}, Ignore Condition);"] + seq) for i in range(3)]))

    # R1: 126 subroutines written by the user plus functions called twice: at most 128 in the build.
    subs = "".join(f"#[subroutine]\nfn s{i}() {{ cnt += {i}; }}\n" for i in range(126))
    calls = "".join(f"s{i}();" for i in range(126))
    fns = "".join(f"fn f{i}(k: Number) {{ cnt += k * {i}; cnt2 += k; cnt3 = max(cnt3, k + {i}); }}\n" for i in range(6))
    fcalls = "".join(f"f{i}({i}); f{i}({i + 1});" for i in range(6))
    c["subs-at-limit"] = ("ovr", "global cnt: Number = 0;\nglobal cnt2: Number = 0;\nglobal cnt3: Number = 0;\n"
                          + subs + fns + f'rule "A" {{ {calls} }}\nrule "B" {{ wait(0.1); {fcalls} }}\n'
                          + 'rule "R" { wait(1); small_message(all_players(), format!("{} {} {}", cnt, cnt2, cnt3)); }\n')
    # R2: 124 globals in use and functions with parameters (F2 needs variables to pass them).
    gl = "".join(f"global g{i}: Number = {i};\n" for i in range(123))
    use = " ".join(f"g{i} += 1;" for i in range(123))
    c["vars-near-limit"] = ("ovr", gl + "global cnt: Number = 0;\n"
                            + "fn three(a: Number, b: Number, c: Number) { cnt += a * b + c; cnt += a; cnt += b * c; }\n"
                            + f'rule "A" {{ {use} three(g1, g2, g3); }}\nrule "B" {{ wait(0.1); three(g4, g5, g6); }}\n'
                            + 'rule "R" { wait(1); small_message(all_players(), format!("{}", cnt)); }\n')
    return c


def scaling():
    """F2 candidates in number, with a background load that makes every simulation costly."""
    c = {}
    for n in (25, 100, 250, 500):
        fns = "".join(f"fn f{i}(k: Number) {{ acc += k * {i + 1}; out[{i % 8}] = out[{i % 8}] + k; acc = max(acc, k); }}\n"
                      for i in range(n))
        a = "".join(f"f{i}(1);" for i in range(n))
        b = "".join(f"f{i}(2);" for i in range(n))
        c[f"scale-fns-{n}"] = ("ovr", BASE + "global out: Array<Number> = [0, 0, 0, 0, 0, 0, 0, 0];\n"
                               "global acc: Number = 0;\n" + fns
                               + f'rule "A" {{ {a} }}\nrule "B" {{ wait(0.1); {b} }}\n' + _report())
    # A program whose simulation alone is heavy: 2,000-element array work every tick.
    heavy = BASE.replace("0..120", "0..2000") + SHARED_FN + "".join(
        f'rule "H{k}" {{ wait({0.05 * k}); work({k}); }}\n' for k in range(10)) + _report()
    c["scale-heavy-sim"] = ("ovr", heavy)
    # Both: a costly simulation and 300 candidates (the most F2 trials at the highest price each).
    fns = "".join(f"fn g{i}(k: Number) {{ acc += k * {i + 1}; out[{i % 8}] = out[{i % 8}] + k; acc = max(acc, k); }}\n"
                  for i in range(300))
    c["scale-heavy-300"] = ("ovr", heavy + fns + 'rule "GA" { ' + "".join(f"g{i}(1);" for i in range(300))
                            + ' }\nrule "GB" { wait(0.1); ' + "".join(f"g{i}(2);" for i in range(300)) + " }\n")
    return c
