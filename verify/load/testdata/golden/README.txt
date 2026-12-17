Golden outputs of refit.py without --proposed, on test_load.golden_series.
Not measurements.

design.md is as phase2/main c414e6a's refit.py wrote it (before the
proposed classes and the block split). refit.md was rewritten on
phase3/load-dose (the entity_pair dose errata): golden_series now moves
P:condition_value and P:raycast by their pastes' doses (1760 and 160 a
tick, not 2000 and 800), which refit.py now checks, and the report has a
"Doses:" line. On that series the refit.py before the change (96695bc)
writes the same report but for that line, so test_load.GoldenOutput still
shows that the default output of a series without the block column is
unchanged.
