#!/usr/bin/env python3
"""Write the presets that tell apart the `General` settings of `modes`, and
the modes themselves, in a copy in any language (Phase II C, settings).

`settings_presets.py` set every mode setting inside one mode, so no copy
showed the `General` block every program's `modes` uses. Here, as there,
entry k (from 1) is in preset i when bit i of k is set, so each entry's
presence across the presets is a number no other entry has:

* `general-<i>.txt` (OR GENERAL 1..4): only Skirmish on, so the game
  writes the settings as the `General` block. Switches are `On`/`Off`
  (the game imports no other word for them); `Spawn Health Packs` is a
  list and keeps `Disabled`.
* `modes-<i>.txt` (OR MODES 1..5): each mode whose bit is set, with no
  settings. The game copies such a mode as a bare line.

  python bench/settings_general_presets.py OUT_DIR

Used by the 2026-12-09 second sitting (evidence
`settings-general-2026-12-09`).
"""
import sys
from pathlib import Path

G = [("Allow Hero Switching", "Off"), ("Enemy Health Bars", "Off"), ("Game Mode Start", "Immediately"),
     ("Health Pack Respawn Time Scalar", "101%"), ("Hero Limit", "2 Per Game"), ("Kill Cam", "Off"),
     ("Kill Feed", "Off"), ("Limit Roles", "2 Of Each Role Per Team"),
     ("Random Hero Role Limit Per Team", "4"), ("Respawn As Random Hero", "On"),
     ("Respawn Time Scalar", "58%"), ("Skins", "Off"), ("Spawn Health Packs", "Disabled"),
     ("Tank Role Passive Health Bonus", "Always Enabled"), ("Team Overlay", "On")]
M = ["Assault", "Bounty Hunter", "Capture the Flag", "Clash 6v6", "Clash", "Control", "Control 6v6",
     "Deathmatch", "Elimination", "Escort 6v6", "Escort", "Flashpoint", "Flashpoint 6v6", "Hybrid",
     "Hybrid 6v6", "Mischief & Magic", "Practice Range", "Push 6v6", "Push", "Skirmish",
     "Stadium Practice Range", "Team Deathmatch"]


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for i in range(len(G).bit_length()):
        keep = "\n".join(f"\t\t\t{k}: {v}" for n, (k, v) in enumerate(G, 1) if n >> i & 1)
        t = (f'settings\n{{\n\tmain\n\t{{\n\t\tDescription: "OR GENERAL {i + 1}"\n\t}}\n\n'
             f"\tmodes\n\t{{\n\t\tSkirmish\n\t\t{{\n\t\t}}\n\n\t\tGeneral\n\t\t{{\n{keep}\n\t\t}}\n\t}}\n}}\n")
        (out / f"general-{i + 1}.txt").write_text(t, encoding="utf-8", newline="\n")
    for i in range(len(M).bit_length()):
        keep = "\n\n".join(f"\t\t{m}\n\t\t{{\n\t\t}}" for n, m in enumerate(M, 1) if n >> i & 1)
        t = (f'settings\n{{\n\tmain\n\t{{\n\t\tDescription: "OR MODES {i + 1}"\n\t}}\n\n'
             f"\tmodes\n\t{{\n{keep}\n\t}}\n}}\n")
        (out / f"modes-{i + 1}.txt").write_text(t, encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
