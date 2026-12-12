# Probe p00: control. Straight-line actions on run-time values; nothing to fold or reuse.
globalvar g_pos
globalvar g_dir
playervar p_hp
rule "control":
    @Event eachPlayer
    @Condition eventPlayer.isAlive()
    eventPlayer.p_hp = eventPlayer.getHealth()
    g_pos = eventPlayer.getPosition()
    g_dir = eventPlayer.getFacingDirection()
    smallMessage(eventPlayer, "{} {}".format(eventPlayer.p_hp, g_pos))
    wait(1)
