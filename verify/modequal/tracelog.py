"""What a scenario's run did, read from `overrust trace --test NAME --values --message-format json`:
the rules and subroutines it reached, the source lines it ran, the event log the scenario's
expectations are matched against, and the most texts and entities alive at once."""

import json
import re

THREAD = re.compile(r'^rule "(.*)"(?: \[player (\d+)\])?$')
TEXT_CREATE = {"Create HUD Text", "Create In-World Text", "Create Progress Bar HUD Text",
               "Create Progress Bar In-World Text"}
TEXT_DESTROY = {"Destroy HUD Text", "Destroy In-World Text", "Destroy Progress Bar HUD Text",
                "Destroy Progress Bar In-World Text"}
TEXT_DESTROY_ALL = {"Destroy All HUD Text", "Destroy All In-World Text", "Destroy All Progress Bar HUD Text",
                    "Destroy All Progress Bar In-World Text"}
ENTITY_CREATE = {"Create Effect", "Create Beam Effect", "Create Icon"}
ENTITY_DESTROY = {"Destroy Effect", "Destroy Icon"}
ENTITY_DESTROY_ALL = {"Destroy All Effects", "Destroy All Icons"}


def load(text):
    """The trace's JSON object, or ValueError."""
    return json.loads(text)


def rules_reached(trace):
    """Names of the rules that started a thread, and of the subroutines called."""
    rules, subs = set(), set()
    for e in trace["entries"]:
        if e["kind"] == "start":
            m = THREAD.match(e["thread"])
            if m:
                rules.add(m.group(1))
        elif e["kind"] == "action" and e["action"] in ("Call Subroutine", "Start Rule") and e.get("args"):
            subs.add(e["args"][0].strip('"'))
    return rules, subs


def lines_run(trace, file):
    """Source lines of `file` (as the trace names it) that had an action run, at any frame depth."""
    out = set()
    for e in trace["entries"]:
        if e["kind"] == "action":
            for f in e.get("frames") or []:
                name, _, line = f.rpartition(":")
                if name == file and line.isdigit():
                    out.add(int(line))
    return out


def actions(trace):
    """The event log: (time, action, args as one text, thread) of every action."""
    return [(e["time"], e["action"], " | ".join(e.get("args") or []), e["thread"])
            for e in trace["entries"] if e["kind"] == "action"]


def match(log, expect):
    """How many actions of the log an expectation names, and whether the count is allowed.
    An expectation: action (exact name), text (a substring of its arguments), thread (a substring of its
    thread), after / before (seconds), and min / max / count (count sets both); min is 1 by default, 0 when only max is given."""
    n = 0
    for t, action, args, thread in log:
        if expect.get("action") and action != expect["action"]:
            continue
        if expect.get("text") and expect["text"] not in args:
            continue
        if expect.get("thread") and expect["thread"] not in thread:
            continue
        if "after" in expect and t < expect["after"]:
            continue
        if "before" in expect and t > expect["before"]:
            continue
        n += 1
    lo = expect.get("count", expect.get("min", 0 if "max" in expect else 1))
    hi = expect.get("count", expect.get("max"))
    return n, n >= lo and (hi is None or n <= hi)


def describe(expect):
    parts = [expect.get("action", "any action")]
    if expect.get("text"):
        parts.append(f'with "{expect["text"]}"')
    if expect.get("thread"):
        parts.append(f'in {expect["thread"]}')
    if "after" in expect or "before" in expect:
        parts.append(f'between {expect.get("after", 0)} s and {expect.get("before", "the end")} s')
    if "count" in expect:
        parts.append(f'exactly {expect["count"]} time(s)')
    else:
        lo, hi = expect.get("min", 0 if "max" in expect else 1), expect.get("max")
        parts.append(f"{lo} to {hi} time(s)" if hi is not None else f"at least {lo} time(s)")
    return " ".join(parts)


def peaks(trace):
    """(most texts, most entities) alive at once, rebuilt from the creates and destroys in the trace. A
    destroy counts when its id is an entity's (`#...`); what a dummy bot's own rules made goes when the bot
    is destroyed (the simulator's `entity.after-leave`, measured in game). An approximation of the game's
    count: `text_count()` asserted in a scenario is the exact figure."""
    texts = entities = peak_t = peak_e = 0
    owned = {}              # player number -> [texts, entities] its own rules made
    slot_of = {}            # (team, slot) of a bot -> its player number
    pending = []            # bots made and not yet seen joining
    seen = set()            # player numbers seen so far: a new one after a bot is made is that bot
    for e in trace["entries"]:
        if e["kind"] == "start":
            m = THREAD.match(e["thread"])
            if m and m.group(2) is not None:
                p = int(m.group(2))
                if p not in seen and pending:
                    slot_of[pending.pop(0)] = p
                seen.add(p)
            continue
        if e["kind"] != "action":
            continue
        a, args = e["action"], e.get("args") or []
        m = THREAD.match(e["thread"])
        player = int(m.group(2)) if m and m.group(2) is not None else None
        if a in TEXT_CREATE or a in ENTITY_CREATE:
            k = 0 if a in TEXT_CREATE else 1
            if k == 0:
                texts += 1
            else:
                entities += 1
            if player is not None:
                owned.setdefault(player, [0, 0])[k] += 1
        elif a in TEXT_DESTROY and args and args[0].startswith("#"):
            texts = max(0, texts - 1)
        elif a in ENTITY_DESTROY and args and args[0].startswith("#"):
            entities = max(0, entities - 1)
        elif a in TEXT_DESTROY_ALL:
            texts = 0
        elif a in ENTITY_DESTROY_ALL:
            entities = 0
        elif a == "Create Dummy Bot" and len(args) >= 3:
            pending.append((args[1], args[2]))
        elif a == "Destroy Dummy Bot" and len(args) >= 2:
            p = slot_of.pop((args[0], args[1]), None)
            if p is not None and p in owned:
                t, n = owned.pop(p)
                texts, entities = max(0, texts - t), max(0, entities - n)
        elif a == "Destroy All Dummy Bots":
            for key, p in list(slot_of.items()):
                t, n = owned.pop(p, (0, 0))
                texts, entities = max(0, texts - t), max(0, entities - n)
            slot_of.clear()
        peak_t, peak_e = max(peak_t, texts), max(peak_e, entities)
    return peak_t, peak_e


def summary(trace):
    """Actions, ticks, the busiest tick and the thread that ran the most actions, from `--summary` JSON."""
    s = trace["summary"]
    top = s["threads"][0] if s.get("threads") else None
    return {"actions": s["actions"], "ticks": s["ticks"], "busiest_time": s["busiest"]["time"],
            "busiest_actions": s["busiest"]["actions"],
            "top_thread": top["thread"] if top else None, "top_thread_actions": top["actions"] if top else 0,
            "lines": s.get("lines", [])}
