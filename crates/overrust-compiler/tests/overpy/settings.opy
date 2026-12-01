#!extension playMoreEffects
#!define VERSION "1.2"
#!define percent(x) (100*(x))
macro HALF = 0.5
enum Hp:
    LOW = 40
    MID
settings {
    "main": {"modeName": "Blizzard Arena", "description": f"v{VERSION}\nby me"},
    "lobby": {"team1Slots": 3 + 2, "allowPlayersInQueue": true, "mapRotation": "afterGame"},
    "gamemodes": {
        "skirmish": {"enabledMaps": [{"antarcticPeninsula": ["morning"]}, "workshopIsland"]},
        "control": {"enabled": false, "scoreToWin": 2},
        "general": {"heroLimit": "off"}
    },
    "heroes": {
        "allTeams": {"ana": {"health%": percent(HALF), "ability1Cooldown%": round(Hp.MID / 3)}},
        "team2": {"general": {"health%": 200}, "enabledHeroes": ["reinhardt"]}
    },
    "workshop": {"Speed": 1.5, "Hard mode": true, "Difficulty": [2]}
}
rule "x":
    hudText(getAllPlayers(), "a", null, null, HudPosition.LEFT, 0, Color.WHITE, Color.WHITE, Color.WHITE, HudReeval.VISIBILITY_AND_STRING, SpecVisibility.DEFAULT)
