# Probe c01 (from OverPy's optimisation list, issue #33): algebraic and boolean identities.
globalvar a
globalvar b
globalvar r1
globalvar r2
globalvar r3
globalvar r4
globalvar r5
globalvar r6
rule "identities":
    @Condition getMatchTime() > 0
    r1 = a + 0
    r2 = b * 1
    r3 = a - a
    r4 = (a > 1) and true
    r5 = not (not (b > 2))
    r6 = not (a > 1 or b > 2)
    wait(1)
    if RULE_CONDITION:
        loop()
