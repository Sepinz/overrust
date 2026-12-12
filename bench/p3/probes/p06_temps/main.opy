# Probe p06: temporaries. Intermediate values named for readability.
# OverPy has no rule-local variables, so they are declared globals (its idiom).
globalvar t_pos
globalvar t_dir
globalvar t_far
globalvar t_hp
globalvar result
playervar p_target
rule "temporaries":
    @Event eachPlayer
    @Condition eventPlayer.isHoldingButton(Button.INTERACT)
    t_pos = eventPlayer.getEyePosition()
    t_dir = eventPlayer.getFacingDirection()
    t_far = t_pos + t_dir * 30
    t_hp = eventPlayer.getHealth() / eventPlayer.getMaxHealth()
    eventPlayer.p_target = raycast(t_pos, t_far, getAllPlayers(), eventPlayer, true).getHitPosition()
    result = t_hp * 100
    wait(0.5)
