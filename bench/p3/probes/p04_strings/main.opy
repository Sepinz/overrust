# Probe p04: strings. A long custom string (over the 128-character limit) and one with six values.
globalvar s1
globalvar s2
globalvar s3
playervar p_k
rule "strings":
    @Event eachPlayer
    @Condition eventPlayer.isAlive()
    bigMessage(eventPlayer, "Welcome to the probe arena. Capture the point, hold it for sixty seconds, and do not let the other team take it back before the timer runs out!")
    smallMessage(eventPlayer, "{} {} {} {} {} {}".format(s1, s2, s3, eventPlayer.p_k, eventPlayer, getMatchTime()))
    wait(2)
