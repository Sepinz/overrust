#!define MAX_ROUNDS 5
#!define bonus(p) (p.score * 2)
#!rulePrefix "demo"

globalvar round = 0
globalvar names
globalvar board 3
globalvar x
playervar score = 0
playervar flags
subroutine award

enum Phase:
    LOBBY
    PLAYING = 4
    OVER

macro Player.doubled():
    self.score * 2

rule "Setup":
    names = ["a", "b", "c"]
    board = [i * 2 for i in names if i != 2]
    hudHeader(getAllPlayers(), "Round {}".format(round), HudPosition.TOP, 1, Color.WHITE)
    switch round:
        case 0:
            round = Phase.PLAYING
            break
        case 1:
            round += 1
        default:
            round = Phase.OVER

rule "Each player":
    @Event eachPlayer
    @Team 1
    @Condition eventPlayer.isAlive()
    @Condition eventPlayer.score < MAX_ROUNDS
    eventPlayer.score++
    eventPlayer.flags[2] = true
    if eventPlayer.score > 3:
        award()
    elif eventPlayer.score == 2:
        eventPlayer.setMoveSpeed(120)
    else:
        smallMessage(eventPlayer, f"score {eventPlayer.score} of {MAX_ROUNDS}")
    while eventPlayer.score < 10 and RULE_CONDITION:
        wait(0.25, Wait.ABORT_WHEN_FALSE)
        eventPlayer.score += bonus(eventPlayer)
    x = eventPlayer.doubled() if eventPlayer.score in board else -1
    if not RULE_CONDITION:
        return
    goto RULE_START

def award():
    @Name "Give the award"
    do:
        wait()
        eventPlayer.score -= 1
    while eventPlayer.score > 0
    bigMessage(eventPlayer, l"Victory")
    eventPlayer.score = max(eventPlayer.score - 1, 0)
    chase(round, 10, rate=1, ChaseReeval.DESTINATION_AND_RATE)
    async(award, AsyncBehavior.NOOP)
