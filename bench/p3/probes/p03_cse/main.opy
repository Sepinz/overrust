# Probe p03: repeated subexpressions. The same distance is computed in a condition and three actions.
#!define CENTER vect(10, 0, 20)
playervar p_d
playervar p_near
rule "repeated distance":
    @Event eachPlayer
    @Condition distance(eventPlayer.getPosition(), CENTER) < 15
    eventPlayer.p_d = distance(eventPlayer.getPosition(), CENTER)
    eventPlayer.p_near = distance(eventPlayer.getPosition(), CENTER) < 5
    smallMessage(eventPlayer, "{} m".format(distance(eventPlayer.getPosition(), CENTER)))
    wait(1)
    if RULE_CONDITION:
        loop()
