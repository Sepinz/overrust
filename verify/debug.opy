# OverRust's OverPy debugging helpers in game (Phase II, D2).
#
# `debug(value)`, `arrayToString(array)` and `buttonToString(button)` are
# built from the text rendering readings of render.ow (V1 to V22, sitting
# of 2026-12-05). This paste shows what they give in game. Each row says
# what the simulator predicts, between < and >, and shows the game's
# result between < and > after `game`. Nothing passes or fails: compare
# them. See verify/README.md, "OverPy debugging helper checks".
#
# Inputs are multiplied by `one`, set at run time, so nothing folds away.

settings {
    "main": {
        "description": "OverRust D2 checks: debug, arrayToString and buttonToString. The rows appear after about 2 seconds."
    },
    "gamemodes": {
        "skirmish": {},
        "general": {
            "gamemodeStartTrigger": "immediately"
        }
    }
}

globalvar one
globalvar three
globalvar empty
globalvar single
globalvar seven
globalvar nothing
globalvar nested
globalvar many
globalvar up
globalvar word
globalvar yes
globalvar ups
globalvar host

rule "Inputs":
    one = 1
    three = [one, 2 * one, 3 * one]
    empty = []
    single = [5 * one]
    seven = 7 * one
    nothing = null
    nested = [[one, 2 * one], [3 * one]]
    many = [one, 2 * one, 3 * one, 4 * one, 5 * one, 6 * one, 7 * one, 8 * one, 9 * one, 10 * one, 11 * one, 12 * one, 13 * one, 14 * one]
    up = vect(0, one, 0)
    word = "abc"
    yes = one == 1
    ups = [vect(0, one, 0), vect(0, one, 0), vect(0, one, 0), vect(0, one, 0), vect(0, one, 0), vect(0, one, 0), vect(0, one, 0), vect(0, one, 0), vect(0, one, 0), vect(0, one, 0), vect(0, one, 0), vect(0, one, 0)]

rule "Lists":
    wait(1)
    # D10 read 0 on 2026-12-11: Host Player may still be Null a second in.
    waitUntil(hostPlayer != null, 99)
    host = hostPlayer
    hudText(getAllPlayers(), "D1", "arrayToString of [1, 2, 3]   <[1, 2, 3]>", "game <{}>".format(arrayToString(three)), HudPosition.RIGHT, 1, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    hudText(getAllPlayers(), "D2", "of an empty array   <[]>", "game <{}>".format(arrayToString(empty)), HudPosition.RIGHT, 2, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    hudText(getAllPlayers(), "D3", "of [5]   <[5]>", "game <{}>".format(arrayToString(single)), HudPosition.RIGHT, 3, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    hudText(getAllPlayers(), "D4", "of 7, of Null   <7> <0>", "game <{}> <{}>".format(arrayToString(seven), arrayToString(nothing)), HudPosition.RIGHT, 4, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    hudText(getAllPlayers(), "D5", "of [[1, 2], [3]]   <[1, 3]>", "game <{}>".format(arrayToString(nested)), HudPosition.RIGHT, 5, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    hudText(getAllPlayers(), "D6", "of 1 to 14   <[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, ...+2]>", "game <{}>".format(arrayToString(many)), HudPosition.RIGHT, 6, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    hudText(getAllPlayers(), "D7", "of Up, of abc, of True   <(0.00, 1.00, 0.00)> <abc> <True>", "game <{}> <{}> <{}>".format(arrayToString(up), arrayToString(word), arrayToString(yes)), HudPosition.RIGHT, 7, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    hudText(getAllPlayers(), "D8", "of [1, 2, 3] sorted down, computed once   <[3, 2, 1]>", "game <{}>".format(arrayToString(sorted(three, lambda x: -x))), HudPosition.RIGHT, 8, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    hudText(getAllPlayers(), "D9", "of 12 copies of Up (240 characters)   <[(0.00, 1.00, 0.00), ... 12 times]>", "game <{}>".format(arrayToString(ups)), HudPosition.RIGHT, 9, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    hudText(getAllPlayers(), "D10", "of the host   <the host's name>", "game <{}>".format(arrayToString(host)), HudPosition.RIGHT, 10, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
    # debug(): its own texts, on the left above the others.
    debug(three)
    debug(seven)
    debug(empty)

rule "Buttons":
    @Event eachPlayer
    wait(1)
    hudText(eventPlayer, "D11", "buttonToString of Primary Fire, Jump, Crouch, Interact   <[[LMB]]> <[SPACE]> <[LCONTROL]> <[F]>", "game <{}> <{}> <{}> <{}>".format(buttonToString(Button.PRIMARY_FIRE), buttonToString(Button.JUMP), buttonToString(Button.CROUCH), buttonToString(Button.INTERACT)), HudPosition.RIGHT, 11, Color.WHITE, Color.YELLOW, Color.WHITE, HudReeval.VISIBILITY_AND_STRING)
