# Probe p02: dead branches. Configuration constants make whole branches unreachable.
#!define DEBUG false
#!define MODE 2
globalvar x
globalvar y
rule "dead branches":
    @Condition x < 100
    if DEBUG:
        bigMessage(getAllPlayers(), "debug {}".format(x))
        x = 0
    if MODE == 1:
        y = 10
    elif MODE == 2:
        y = 20
    else:
        y = 30
    x += 1
    wait(1)
    if RULE_CONDITION:
        loop()
