# Probe p05: arrays. Filter, sort, map, count and membership on player arrays.
globalvar alive
globalvar ranked
globalvar hps
globalvar top
globalvar n
playervar p_score
rule "arrays":
    @Condition getMatchTime() > 0
    alive = [p for p in getAllPlayers() if p.isAlive() and p.p_score > 2]
    ranked = sorted(alive, lambda p: -p.p_score)
    hps = [p.getHealth() for p in ranked]
    top = ranked[0]
    n = len(alive)
    if top in getPlayers(Team.1):
        n += 100
    wait(1)
    if RULE_CONDITION:
        loop()
