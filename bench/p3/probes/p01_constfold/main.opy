# Probe p01: constant folding. Every right-hand side is a compile-time constant.
#!define SPEED 4
#!define SCALE 2.5
globalvar a
globalvar b
globalvar c
globalvar d
globalvar e
globalvar f
rule "constants":
    a = 2 * 3 + 4 * SPEED
    b = vect(1, 2, 3) + vect(4, 5, 6) * SCALE
    c = (10 / 4) * 2 - SPEED % 3
    d = not (1 > 2) and (3 >= 3)
    e = abs(-5) + max(3, 7) - min(1, SPEED)
    f = [SPEED * 2, SPEED * 3, SPEED * 4]
