# Probe c02 (OverPy issue #33 "function patterns replaced with builtins"; OSTW wiki "Value In Array(x, 0) becomes First Of"):
# index patterns that have dedicated Workshop values.
globalvar arr
globalvar first
globalvar last
globalvar everyone
globalvar heroes
rule "builtin patterns":
    @Condition getMatchTime() > 0
    arr = [p.getHealth() for p in getAllPlayers()]
    first = arr[0]
    last = arr[len(arr) - 1]
    everyone = getPlayers(Team.ALL)
    heroes = len([p for p in getAllPlayers() if p.getCurrentHero() == Hero.ANA])
    wait(1)
    if RULE_CONDITION:
        loop()
