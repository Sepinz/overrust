globalvar base
globalvar step
globalvar folded
globalvar scaled
globalvar folded_n
globalvar scaled_n

rule "fresh: constant product folded vs scaled at run time":
    base = 0.135
    step = -0.15
    folded = vect(0, base, 0) + vect(0, -0.15 * 7, 0)
    scaled = vect(0, base, 0) + vect(0, step, 0) * 7
    folded_n = base + -0.15 * 7
    scaled_n = base + step * 7
