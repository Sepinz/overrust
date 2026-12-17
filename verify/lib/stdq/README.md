# verify/lib/stdq: qualification of the std libraries beyond entity and ui

Independent, black-box checks of `std::timer`, `std::round`, `std::zone`,
`std::players`, `std::hud`, `std::math`, `std::vec`, `std::array`, the
pending `modifiers`, and the flagship mode's harness. Stdlib-only Python, run
with `python -I`; expected values come from the contracts, never from the
library source. No library or compiler file is changed here.

| Path | What |
|---|---|
| `contracts/` | one contract per library: promises (rows), limits, resource use, failure behaviour |
| `QUESTIONS.md` | every ambiguity as a question for Session 1, and the defect found |
| `PLAN.md` | the test plan, how to run it, and the results on rc5-docs dec9ee20 |
| `gen_props.py`, `refs.py` | seeded property programs and their reference values |
| `gen_limits.py` | limit tests (0 to 3 steps around each limit) and probes |
| `modes/` | the interaction mode `arena.ovr`, and test appendices for it and the examples |
| `interact.py`, `identity.py`, `budgets.py`, `budgets.json` | the interaction, identity and budget layers |
| `run.py` | runs the layers, writes `report.json` |
| `pastes/` | in-game pastes S1, S2 and their sheet: PREPARED, NOT RUN |
| `flagship/` | the flagship qualification plan and `hooks.py` |
| `repros/` | minimal reproductions of defects |
| `test_stdq.py` | tests of the harness itself |
