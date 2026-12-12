# Probe c03 (OSTW wiki: vectors replaced by Up/Down/... constants, "save 12-14 elements"): unit and zero vector literals.
globalvar v1
globalvar v2
globalvar v3
globalvar v4
globalvar v5
globalvar v6
rule "vector constants":
    v1 = vect(0, 1, 0)
    v2 = vect(0, -1, 0)
    v3 = vect(1, 0, 0)
    v4 = vect(-1, 0, 0)
    v5 = vect(0, 0, 1)
    v6 = vect(0, 0, 0)
