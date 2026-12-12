# Probe c06 (OverPy issue #238: 0/1/zero vector arguments rewritten as False/True/Null): constant 0 and 1 arguments.
globalvar a
globalvar b
globalvar c
playervar p_n
rule "zero and one":
    @Event eachPlayer
    @Condition eventPlayer.isAlive()
    a = 0
    b = 1
    c = vect(0, 0, 0)
    eventPlayer.p_n = 0
    eventPlayer.setDamageDealt(1)
    wait(1)
