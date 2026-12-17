# S7a refit from the published figures of 2026-12-01

Provisional: refit from the B - A figures and intervals published in
docs/qualification/v0.9.0.md; the raw readings were lost. No prices file.
Series: SERIES; kept window: each block after its first 250 ticks.
Bootstrap: 40 parametric draws, seed 7, centred on the published figures.
Doses: 21 figures at a recorded n per tick, each its paste's and its series'; 8 fixed workloads.
Condition counting on-change-strict is the simulator's assumption, supported only
qualitatively by A18/A19; both condition models are reported. chi2 ranks models;
a model with chi2 far above its degrees of freedom is rejected by these figures.

## Conditions counted every-tick

Simulated B - A work per tick (classes that move):

| Exp | action | value | condition_check | condition_value | custom_string | call_subroutine | start_rule | raycast | array_element | entity_pair | reevaluation | nearest_walkable |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| A18 | 3.0 | 2.9 |  | 600.0 |  |  |  |  |  |  |  |  |
| O6 | -488.0 | -968.0 |  |  |  |  |  |  | 400.0 |  |  |  |
| O7 | -4.0 | -24.0 |  |  |  |  |  |  |  |  |  |  |
| P-action | 1000.0 | 1000.0 |  |  |  |  |  |  |  |  |  |  |
| P-condition_value |  |  |  | 1760.0 |  |  |  |  |  |  |  |  |
| P-raycast |  | 800.0 |  |  |  |  |  | 160.0 |  |  |  |  |
| P-value |  | 3200.0 |  |  |  |  |  |  |  |  |  |  |
| S12 |  |  |  | 1200.0 |  |  |  |  |  |  |  |  |
| S13 |  |  |  |  |  |  |  |  |  |  |  |  |

* P-custom_string: no series (not simulated)
* P-call_subroutine: no series (not simulated)
* P-start_rule: no series (not simulated)
* P-array_element: no series (not simulated)
* P-entity_pair: no series (not simulated)
* P-condition_check: no series (not simulated)
* X-team: no series (not simulated)
* A19s: no series (not simulated)
* A19n: no series (not simulated)
* S14: no series (not simulated)
* O2: no series (not simulated)
* O3: no series (not simulated)
* O4: no series (not simulated)
* O4: no series (not simulated)
* O8: no series (not simulated)
* O9: no series (not simulated)
* O9: no series (not simulated)
* O10: no series (not simulated)
* O7 left out of the fit (chosen after seeing the misfits; a hypothesis, not tested): bot state re-issues have no class in the work vector (simulated B - A is a few dozen actions and values)
* S13 left out of the fit (chosen after seeing the misfits; a hypothesis, not tested): 4 bots against none: a base load, not work
* A B - A below 0.5 work per tick counts as 0 (the harness's own work).

### generic+surcharge

Figures used: 8 of 11 (left out: O7, S13).
chi2 3600.3 on 5 degrees of freedom; 27264.4 with the left-out figures kept.
Leave-one-experiment-out RMS error 34.0 s.e. over 5 figures; not predictable when held out (the only figure moving a term): O6, P-raycast.

| Term | Price per 1000 per tick | 95% | Moved by |
|---|---|---|---|
| generic | 5.576 | [5.376, 5.711] bootstrap | A18, O6, P-action, P-condition_value, P-raycast, P-value, S12 |
| custom_string | unpriced | | no experiment moves it |
| call_subroutine | unpriced | | no experiment moves it |
| start_rule | unpriced | | no experiment moves it |
| raycast | 33.367 | [28.540, 37.305] bootstrap | P-raycast |
| array_element | 10.435 | [8.696, 11.925] bootstrap | O6 |
| entity_pair | unpriced | | no experiment moves it |
| reevaluation | unpriced | | no experiment moves it |
| nearest_walkable | unpriced | | no experiment moves it |


| Exp | Session | Published | Predicted | (y - pred) / s.e. |
|---|---|---|---|---|
| P-action | 1 | +2.4 | +11.2 | -21.4 |
| P-value | 1 | +12.6 | +17.8 | -13.7 |
| P-raycast | 1 | +9.8 | +9.8 | +0.0 |
| P-condition_value | 1 | +31.7 | +9.8 | +53.6 |
| A18 | 1 | -0.2 | +3.4 | -8.8 |
| S12 | 1 | +6.9 | +6.7 | +0.5 |
| O6 | 1 | -3.8 | -3.9 | +0.4 |
| O6 | 2 | -4.3 | -3.9 | -0.6 |
| S13 (left out) | 1 | +4.5 | +0.0 | +10.4 |
| O7 (left out) | 1 | -91.8 | -0.2 | -123.9 |
| O7 (left out) | 2 | -108.8 | -0.2 | -90.6 |

### per-class

Figures used: 8 of 11 (left out: O7, S13).
chi2 1320.4 on 5 degrees of freedom; 25015.5 with the left-out figures kept.
Leave-one-experiment-out RMS error 31.0 s.e. over 5 figures; not predictable when held out (the only figure moving a term): O6, P-raycast.

| Term | Price per 1000 per tick | 95% | Moved by |
|---|---|---|---|
| action | 0, not identified (at the bound) | <= 9.927 profile | A18, O6, P-action |
| value | 3.839 | [3.591, 4.062] bootstrap | A18, O6, P-action, P-raycast, P-value |
| condition_check | unpriced | | no experiment moves it |
| condition_value | 13.056 | [12.732, 13.401] bootstrap | A18, P-condition_value, S12 |
| custom_string | unpriced | | no experiment moves it |
| call_subroutine | unpriced | | no experiment moves it |
| start_rule | unpriced | | no experiment moves it |
| raycast | 42.055 | [39.551, 45.308] bootstrap | P-raycast |
| array_element | 0, not identified (at the bound) | <= 24.870 profile | O6 |
| entity_pair | unpriced | | no experiment moves it |
| reevaluation | unpriced | | no experiment moves it |
| nearest_walkable | unpriced | | no experiment moves it |


| Exp | Session | Published | Predicted | (y - pred) / s.e. |
|---|---|---|---|---|
| P-action | 1 | +2.4 | +3.8 | -3.5 |
| P-value | 1 | +12.6 | +12.3 | +0.8 |
| P-raycast | 1 | +9.8 | +9.8 | -0.0 |
| P-condition_value | 1 | +31.7 | +23.0 | +21.4 |
| A18 | 1 | -0.2 | +7.8 | -19.7 |
| S12 | 1 | +6.9 | +15.7 | -21.5 |
| O6 | 1 | -3.8 | -3.7 | -0.2 |
| O6 | 2 | -4.3 | -3.7 | -0.9 |
| S13 (left out) | 1 | +4.5 | +0.0 | +10.4 |
| O7 (left out) | 1 | -91.8 | -0.1 | -124.0 |
| O7 (left out) | 2 | -108.8 | -0.1 | -90.7 |

### per-class+bots

Figures used: 9 of 11 (left out: O7).
chi2 1320.4 on 5 degrees of freedom; 24907.8 with the left-out figures kept.
Leave-one-experiment-out RMS error 31.0 s.e. over 5 figures; not predictable when held out (the only figure moving a term): O6, P-raycast, S13.

| Term | Price per 1000 per tick | 95% | Moved by |
|---|---|---|---|
| action | 0, not identified (at the bound) | <= 9.927 profile | A18, O6, P-action |
| value | 3.839 | [3.677, 3.984] bootstrap | A18, O6, P-action, P-raycast, P-value |
| condition_check | unpriced | | no experiment moves it |
| condition_value | 13.056 | [12.788, 13.302] bootstrap | A18, P-condition_value, S12 |
| custom_string | unpriced | | no experiment moves it |
| call_subroutine | unpriced | | no experiment moves it |
| start_rule | unpriced | | no experiment moves it |
| raycast | 42.055 | [38.132, 46.481] bootstrap | P-raycast |
| array_element | 0, not identified (at the bound) | <= 24.870 profile | O6 |
| entity_pair | unpriced | | no experiment moves it |
| reevaluation | unpriced | | no experiment moves it |
| nearest_walkable | unpriced | | no experiment moves it |
| bots (per bot) | 1.125 | [0.908, 1.278] bootstrap | S13 |


| Exp | Session | Published | Predicted | (y - pred) / s.e. |
|---|---|---|---|---|
| P-action | 1 | +2.4 | +3.8 | -3.5 |
| P-value | 1 | +12.6 | +12.3 | +0.8 |
| P-raycast | 1 | +9.8 | +9.8 | -0.0 |
| P-condition_value | 1 | +31.7 | +23.0 | +21.4 |
| A18 | 1 | -0.2 | +7.8 | -19.7 |
| S12 | 1 | +6.9 | +15.7 | -21.5 |
| S13 | 1 | +4.5 | +4.5 | +0.0 |
| O6 | 1 | -3.8 | -3.7 | -0.2 |
| O6 | 2 | -4.3 | -3.7 | -0.9 |
| O7 (left out) | 1 | -91.8 | -0.1 | -124.0 |
| O7 (left out) | 2 | -108.8 | -0.1 | -90.7 |

## Conditions counted on-change-strict

Simulated B - A work per tick (classes that move):

| Exp | action | value | condition_check | condition_value | custom_string | call_subroutine | start_rule | raycast | array_element | entity_pair | reevaluation | nearest_walkable |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| A18 | 3.0 | 2.9 |  |  |  |  |  |  |  |  |  |  |
| O6 | -488.0 | -968.0 |  |  |  |  |  |  | 400.0 |  |  |  |
| O7 | -4.0 | -24.0 |  |  |  |  |  |  |  |  |  |  |
| P-action | 1000.0 | 1000.0 |  |  |  |  |  |  |  |  |  |  |
| P-condition_value |  |  |  | 1760.0 |  |  |  |  |  |  |  |  |
| P-raycast |  | 800.0 |  |  |  |  |  | 160.0 |  |  |  |  |
| P-value |  | 3200.0 |  |  |  |  |  |  |  |  |  |  |
| S12 |  |  |  |  |  |  |  |  |  |  |  |  |
| S13 |  |  |  |  |  |  |  |  |  |  |  |  |

* P-custom_string: no series (not simulated)
* P-call_subroutine: no series (not simulated)
* P-start_rule: no series (not simulated)
* P-array_element: no series (not simulated)
* P-entity_pair: no series (not simulated)
* P-condition_check: no series (not simulated)
* X-team: no series (not simulated)
* A19s: no series (not simulated)
* A19n: no series (not simulated)
* S14: no series (not simulated)
* O2: no series (not simulated)
* O3: no series (not simulated)
* O4: no series (not simulated)
* O4: no series (not simulated)
* O8: no series (not simulated)
* O9: no series (not simulated)
* O9: no series (not simulated)
* O10: no series (not simulated)
* O7 left out of the fit (chosen after seeing the misfits; a hypothesis, not tested): bot state re-issues have no class in the work vector (simulated B - A is a few dozen actions and values)
* S13 left out of the fit (chosen after seeing the misfits; a hypothesis, not tested): 4 bots against none: a base load, not work
* A B - A below 0.5 work per tick counts as 0 (the harness's own work).

### generic+surcharge

Figures used: 8 of 11 (left out: O7, S13).
chi2 3808.1 on 5 degrees of freedom; 27470.7 with the left-out figures kept.
Leave-one-experiment-out RMS error 36.3 s.e. over 5 figures; not predictable when held out (the only figure moving a term): O6, P-raycast.

| Term | Price per 1000 per tick | 95% | Moved by |
|---|---|---|---|
| generic | 5.679 | [5.527, 5.854] bootstrap | A18, O6, P-action, P-condition_value, P-raycast, P-value |
| custom_string | unpriced | | no experiment moves it |
| call_subroutine | unpriced | | no experiment moves it |
| start_rule | unpriced | | no experiment moves it |
| raycast | 32.856 | [29.228, 36.763] bootstrap | P-raycast |
| array_element | 10.807 | [8.943, 13.092] bootstrap | O6 |
| entity_pair | unpriced | | no experiment moves it |
| reevaluation | unpriced | | no experiment moves it |
| nearest_walkable | unpriced | | no experiment moves it |


| Exp | Session | Published | Predicted | (y - pred) / s.e. |
|---|---|---|---|---|
| P-action | 1 | +2.4 | +11.4 | -21.9 |
| P-value | 1 | +12.6 | +18.2 | -14.6 |
| P-raycast | 1 | +9.8 | +9.8 | -0.0 |
| P-condition_value | 1 | +31.7 | +10.0 | +53.2 |
| A18 | 1 | -0.2 | +0.0 | -0.6 |
| S12 | 1 | +6.9 | +0.0 | +16.9 |
| O6 | 1 | -3.8 | -3.9 | +0.4 |
| O6 | 2 | -4.3 | -3.9 | -0.6 |
| S13 (left out) | 1 | +4.5 | +0.0 | +10.4 |
| O7 (left out) | 1 | -91.8 | -0.2 | -123.9 |
| O7 (left out) | 2 | -108.8 | -0.2 | -90.6 |

### per-class

Figures used: 8 of 11 (left out: O7, S13).
chi2 300.0 on 5 degrees of freedom; 23995.1 with the left-out figures kept.
Leave-one-experiment-out RMS error 9.1 s.e. over 4 figures; not predictable when held out (the only figure moving a term): O6, P-condition_value, P-raycast.

| Term | Price per 1000 per tick | 95% | Moved by |
|---|---|---|---|
| action | 0, not identified (at the bound) | <= 4.107 profile | A18, O6, P-action |
| value | 3.840 | [3.676, 4.099] bootstrap | A18, O6, P-action, P-raycast, P-value |
| condition_check | unpriced | | no experiment moves it |
| condition_value | 18.011 | [17.534, 18.410] bootstrap | P-condition_value |
| custom_string | unpriced | | no experiment moves it |
| call_subroutine | unpriced | | no experiment moves it |
| start_rule | unpriced | | no experiment moves it |
| raycast | 42.047 | [37.806, 45.704] bootstrap | P-raycast |
| array_element | 0, not identified (at the bound) | <= 11.110 profile | O6 |
| entity_pair | unpriced | | no experiment moves it |
| reevaluation | unpriced | | no experiment moves it |
| nearest_walkable | unpriced | | no experiment moves it |


| Exp | Session | Published | Predicted | (y - pred) / s.e. |
|---|---|---|---|---|
| P-action | 1 | +2.4 | +3.8 | -3.5 |
| P-value | 1 | +12.6 | +12.3 | +0.8 |
| P-raycast | 1 | +9.8 | +9.8 | +0.0 |
| P-condition_value | 1 | +31.7 | +31.7 | -0.0 |
| A18 | 1 | -0.2 | +0.0 | -0.5 |
| S12 | 1 | +6.9 | +0.0 | +16.9 |
| O6 | 1 | -3.8 | -3.7 | -0.2 |
| O6 | 2 | -4.3 | -3.7 | -0.9 |
| S13 (left out) | 1 | +4.5 | +0.0 | +10.4 |
| O7 (left out) | 1 | -91.8 | -0.1 | -124.0 |
| O7 (left out) | 2 | -108.8 | -0.1 | -90.7 |

### per-class+bots

Figures used: 9 of 11 (left out: O7).
chi2 300.0 on 5 degrees of freedom; 23887.4 with the left-out figures kept.
Leave-one-experiment-out RMS error 9.1 s.e. over 4 figures; not predictable when held out (the only figure moving a term): O6, P-condition_value, P-raycast, S13.

| Term | Price per 1000 per tick | 95% | Moved by |
|---|---|---|---|
| action | 0, not identified (at the bound) | <= 4.107 profile | A18, O6, P-action |
| value | 3.840 | [3.665, 4.088] bootstrap | A18, O6, P-action, P-raycast, P-value |
| condition_check | unpriced | | no experiment moves it |
| condition_value | 18.011 | [17.619, 18.442] bootstrap | P-condition_value |
| custom_string | unpriced | | no experiment moves it |
| call_subroutine | unpriced | | no experiment moves it |
| start_rule | unpriced | | no experiment moves it |
| raycast | 42.047 | [37.569, 47.596] bootstrap | P-raycast |
| array_element | 0, not identified (at the bound) | <= 11.110 profile | O6 |
| entity_pair | unpriced | | no experiment moves it |
| reevaluation | unpriced | | no experiment moves it |
| nearest_walkable | unpriced | | no experiment moves it |
| bots (per bot) | 1.125 | [0.872, 1.265] bootstrap | S13 |


| Exp | Session | Published | Predicted | (y - pred) / s.e. |
|---|---|---|---|---|
| P-action | 1 | +2.4 | +3.8 | -3.5 |
| P-value | 1 | +12.6 | +12.3 | +0.8 |
| P-raycast | 1 | +9.8 | +9.8 | +0.0 |
| P-condition_value | 1 | +31.7 | +31.7 | -0.0 |
| A18 | 1 | -0.2 | +0.0 | -0.5 |
| S12 | 1 | +6.9 | +0.0 | +16.9 |
| S13 | 1 | +4.5 | +4.5 | +0.0 |
| O6 | 1 | -3.8 | -3.7 | -0.2 |
| O6 | 2 | -4.3 | -3.7 | -0.9 |
| O7 (left out) | 1 | -91.8 | -0.1 | -124.0 |
| O7 (left out) | 2 | -108.8 | -0.1 | -90.7 |

