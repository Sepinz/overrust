# Probe c07 (OSTW wiki "Optimizing": inline helpers are copied at every call site): one helper used six times, each language's idiom.
#!define SCORE_OF(p) (p.p_kills * 3 + p.p_assists - p.p_deaths)
globalvar best
globalvar worst
globalvar total
playervar p_kills
playervar p_assists
playervar p_deaths
playervar p_rating
rule "helper":
    @Event eachPlayer
    @Condition eventPlayer.isAlive()
    eventPlayer.p_rating = SCORE_OF(eventPlayer)
    best = max(best, SCORE_OF(eventPlayer))
    worst = min(worst, SCORE_OF(eventPlayer))
    total += SCORE_OF(eventPlayer)
    smallMessage(eventPlayer, "{}".format(SCORE_OF(eventPlayer)))
    if SCORE_OF(eventPlayer) > 10:
        eventPlayer.p_kills = 0
    wait(1)
