# King of the Hill -- benchmark gamemode (OverPy version).
#
# Hand-written for the OverRust benchmark suite; implements the same logic as
# koth.ovr and koth.del rule by rule. See koth.ovr for a description.

#!define WIN_SCORE 100
#!define HILL_TIME 60
#!define HILL_RADIUS 6
#!define CAPTURE_RATE 10
#!define STREAK_BONUS 3

enum Phase:
    SETUP,
    PLAYING,
    OVERTIME,
    ENDED

globalvar phase
globalvar hill_positions
globalvar hill_index
globalvar hill_pos
globalvar hill_timer
globalvar owner
globalvar progress
globalvar capturer
globalvar count1
globalvar count2
globalvar score1
globalvar score2
globalvar contested
globalvar leader
globalvar hill_effect
globalvar hill_icon
globalvar team
globalvar iter
globalvar i

playervar on_hill
playervar hill_time
playervar kills
playervar streak
playervar best_streak
playervar hud

subroutine spawn_hill
subroutine reset_player

# ------------------------------------------------------------------ helpers

#!define TEAM_NUMBER(p) (1 if p.getTeam() == Team.1 else 2)
#!define OWNER_COLOR (Color.TEAM_1 if owner == 1 else (Color.TEAM_2 if owner == 2 else Color.WHITE))

def spawn_hill():
    @Name "spawn_hill"
    destroyEffect(hill_effect)
    destroyIcon(hill_icon)
    hill_pos = hill_positions[hill_index]
    createEffect(getAllPlayers(), Effect.RING, Color.WHITE, hill_pos, HILL_RADIUS, EffectReeval.VISIBILITY_POSITION_RADIUS_AND_COLOR)
    hill_effect = getLastCreatedEntity()
    createIcon(getAllPlayers(), hill_pos + vect(0, 3, 0), Icon.FLAG, IconReeval.VISIBILITY_POSITION_AND_COLOR, Color.WHITE, true)
    hill_icon = getLastCreatedEntity()
    owner = 0
    progress = 0
    capturer = 0
    hill_timer = HILL_TIME
    bigMessage(getAllPlayers(), "The hill has moved! ({} / {})".format(hill_index + 1, len(hill_positions)))

def reset_player():
    @Name "reset_player"
    eventPlayer.streak = 0
    eventPlayer.on_hill = false
    eventPlayer.setMoveSpeed(100)
    eventPlayer.clearStatusEffect(Status.BURNING)

# -------------------------------------------------------------------- setup

rule "Setup: hills and global HUD":
    hill_positions = [vect(0, 0, 0), vect(40, 2, -15), vect(-35, 4, 20), vect(10, 8, 45)]
    hill_index = 0
    spawn_hill()
    hudText(getAllPlayers(), "Team 1: {} / {}".format(score1, WIN_SCORE), null, null, HudPosition.TOP, 0, Color.TEAM_1, Color.WHITE, Color.WHITE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)
    hudText(getAllPlayers(), "Team 2: {} / {}".format(score2, WIN_SCORE), null, null, HudPosition.TOP, 1, Color.TEAM_2, Color.WHITE, Color.WHITE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)
    hudText(getAllPlayers(), null, "Hill moves in {} s".format(hill_timer), null, HudPosition.TOP, 2, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)
    hudText(getAllPlayers(), null, null, "Leader: {} ({} s on hill)".format(leader, leader.hill_time), HudPosition.RIGHT, 0, Color.WHITE, Color.WHITE, Color.ORANGE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)
    progressBarHud(getAllPlayers(), progress, "Capturing: team {}".format(capturer), HudPosition.TOP, 3, Color.WHITE, Color.WHITE, ProgressHudReeval.VISIBILITY_VALUES_AND_COLOR, SpecVisibility.DEFAULT)
    setMatchTime(1200)
    phase = Phase.PLAYING

rule "Player joined: personal HUD":
    @Event eachPlayer
    eventPlayer.hill_time = 0
    eventPlayer.kills = 0
    hudText(eventPlayer, null, "Time on hill: {} s".format(eventPlayer.hill_time), "Kills: {}   Best streak: {}".format(eventPlayer.kills, eventPlayer.best_streak), HudPosition.LEFT, 0, Color.WHITE, Color.SKY_BLUE, Color.WHITE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)
    eventPlayer.hud = getLastCreatedText()

# ------------------------------------------------------------- hill presence

rule "Enter hill":
    @Event eachPlayer
    @Condition phase == Phase.PLAYING
    @Condition eventPlayer.isAlive()
    @Condition distance(eventPlayer.getPosition(), hill_pos) <= HILL_RADIUS
    eventPlayer.on_hill = true
    smallMessage(eventPlayer, "You are on the hill")

rule "Leave hill":
    @Event eachPlayer
    @Condition eventPlayer.on_hill
    @Condition not eventPlayer.isAlive() or distance(eventPlayer.getPosition(), hill_pos) > HILL_RADIUS
    eventPlayer.on_hill = false

rule "Time on hill":
    @Event eachPlayer
    @Condition eventPlayer.on_hill
    wait(1, Wait.ABORT_WHEN_FALSE)
    eventPlayer.hill_time += 1
    if eventPlayer.hill_time % 30 == 0:
        smallMessage(eventPlayer, "{} seconds on the hill!".format(eventPlayer.hill_time))
        playEffect(getAllPlayers(), DynamicEffect.GOOD_PICKUP_EFFECT, Color.YELLOW, eventPlayer.getPosition(), 1)
    if RULE_CONDITION:
        loop()

# --------------------------------------------------------------- capture logic

rule "Count players on hill":
    @Condition phase == Phase.PLAYING or phase == Phase.OVERTIME
    count1 = len([p for p in getPlayers(Team.1) if p.on_hill and p.isAlive()])
    count2 = len([p for p in getPlayers(Team.2) if p.on_hill and p.isAlive()])
    contested = count1 > 0 and count2 > 0
    wait(0.25)
    if RULE_CONDITION:
        loop()

rule "Capture progress":
    @Condition phase == Phase.PLAYING
    @Condition not contested
    @Condition count1 > 0 or count2 > 0
    team = 1 if count1 > 0 else 2
    if team == owner:
        progress = 0
        capturer = 0
    else:
        if capturer != team:
            capturer = team
            progress = 0
        progress = min(progress + CAPTURE_RATE * max(count1, count2), 100)
        if progress >= 100:
            owner = capturer
            capturer = 0
            progress = 0
            bigMessage(getAllPlayers(), "Team {} captured the hill!".format(owner))
            playEffect(getAllPlayers(), DynamicEffect.RING_EXPLOSION, OWNER_COLOR, hill_pos, HILL_RADIUS * 2)
    wait(1)
    if RULE_CONDITION:
        loop()

rule "Contested":
    @Condition phase == Phase.PLAYING
    @Condition contested
    smallMessage(getAllPlayers(), "The hill is contested!")
    playEffect(getAllPlayers(), DynamicEffect.BAD_EXPLOSION, Color.RED, hill_pos, HILL_RADIUS)
    wait(2)
    if RULE_CONDITION:
        loop()

rule "Score":
    @Condition phase == Phase.PLAYING or phase == Phase.OVERTIME
    @Condition owner != 0
    wait(1, Wait.ABORT_WHEN_FALSE)
    if not contested:
        if owner == 1:
            score1 += 1
        else:
            score2 += 1
    if RULE_CONDITION:
        loop()

rule "Hill timer":
    @Condition phase == Phase.PLAYING
    wait(1, Wait.ABORT_WHEN_FALSE)
    hill_timer -= 1
    if hill_timer <= 0:
        hill_index = (hill_index + 1) % len(hill_positions)
        spawn_hill()
    elif hill_timer == 10:
        smallMessage(getAllPlayers(), "The hill moves in 10 seconds")
    if RULE_CONDITION:
        loop()

# ------------------------------------------------------------------ endgame

rule "Overtime":
    @Condition phase == Phase.PLAYING
    @Condition getMatchTime() < 30
    @Condition contested
    phase = Phase.OVERTIME
    bigMessage(getAllPlayers(), "OVERTIME")
    setMatchTime(30)
    waitUntil(not contested, 30)
    phase = Phase.PLAYING

rule "Team 1 wins":
    @Condition phase != Phase.ENDED
    @Condition score1 >= WIN_SCORE
    phase = Phase.ENDED
    bigMessage(getAllPlayers(), "Team 1 wins {} to {}".format(score1, score2))
    declareTeamVictory(Team.1)

rule "Team 2 wins":
    @Condition phase != Phase.ENDED
    @Condition score2 >= WIN_SCORE
    phase = Phase.ENDED
    bigMessage(getAllPlayers(), "Team 2 wins {} to {}".format(score2, score1))
    declareTeamVictory(Team.2)

rule "Time up":
    @Condition phase == Phase.PLAYING
    @Condition getMatchTime() <= 0
    phase = Phase.ENDED
    if score1 > score2:
        declareTeamVictory(Team.1)
    elif score2 > score1:
        declareTeamVictory(Team.2)
    else:
        declareRoundDraw()

# ---------------------------------------------------------- players & combat

rule "Kill streak":
    @Event playerDealtFinalBlow
    @Condition attacker != victim
    eventPlayer.kills += 1
    eventPlayer.streak += 1
    if eventPlayer.streak > eventPlayer.best_streak:
        eventPlayer.best_streak = eventPlayer.streak
    if eventPlayer.streak >= STREAK_BONUS:
        smallMessage(getAllPlayers(), "{} is on a {} kill streak!".format(eventPlayer, eventPlayer.streak))
        eventPlayer.setMoveSpeed(100 + min(eventPlayer.streak * 5, 30))
        heal(eventPlayer, null, 50)
    if eventPlayer.on_hill:
        eventPlayer.hill_time += 2

rule "Died":
    @Event playerDied
    if eventPlayer.streak >= STREAK_BONUS:
        smallMessage(getAllPlayers(), "{}'s streak of {} was ended".format(eventPlayer, eventPlayer.streak))
    reset_player()

rule "Leaderboard":
    @Condition phase != Phase.SETUP
    leader = sorted(getAllPlayers(), lambda p: p.hill_time).last()
    iter = [p for p in getAllPlayers() if p.hill_time > 0]
    for i in range(len(iter)):
        if iter[i].hill_time >= leader.hill_time - 5 and iter[i] != leader:
            smallMessage(iter[i], "You are close to the lead ({} s behind)".format(leader.hill_time - iter[i].hill_time))
    wait(5)
    if RULE_CONDITION:
        loop()

rule "Respawn on hill team":
    @Event eachPlayer
    @Condition not eventPlayer.isAlive()
    wait(1)
    if owner == TEAM_NUMBER(eventPlayer):
        eventPlayer.setRespawnTime(4)
    else:
        eventPlayer.setRespawnTime(8)
