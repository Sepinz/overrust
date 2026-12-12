# Probe c04 (OverPy issue #238, size rewrites of repeated and string arrays): constant data tables.
globalvar spawns
globalvar names
globalvar costs
rule "data tables":
    spawns = [vect(10, 0, 5), vect(-12, 2, 8), vect(30, 4, -20), vect(-25, 1, -15), vect(5, 6, 40), vect(-40, 0, 12), vect(18, 3, -33), vect(-8, 7, 27), vect(44, 2, 9), vect(-36, 5, -5)]
    names = ["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel"]
    costs = [100, 150, 200, 250, 300, 350, 400, 450, 500, 550, 600, 650]
