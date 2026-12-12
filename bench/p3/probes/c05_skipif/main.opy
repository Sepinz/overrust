# Probe c05 (OverPy issue #238: `if` becomes `skip if` when it saves elements): small guarded blocks.
globalvar hp
playervar p_lvl
playervar p_xp
rule "small ifs":
    @Event eachPlayer
    @Condition eventPlayer.isAlive()
    if eventPlayer.p_xp > 100:
        eventPlayer.p_lvl += 1
    if eventPlayer.p_lvl > 5:
        eventPlayer.p_xp = 0
    if eventPlayer.getHealth() < 50:
        heal(eventPlayer, null, 10)
    if hp > 3:
        hp -= 1
    wait(1)
