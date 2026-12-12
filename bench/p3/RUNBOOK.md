# Phase III runbook: the exact order of a pass

Set up once with `python bench/p3/setup3.py` and `python bench/opy_corpus.py --verify`. Then run
each pass (`A`, then `B` at least one hour later) from the repository root. Close other
applications first, and leave the machine idle while timing phases run.

```
python bench/p3/bench3.py env    --pass A
python bench/p3/bench3.py verify --pass A --corpus
python bench/p3/bench3.py equiv  --pass A
python bench/p3/bench3.py equiv  --pass A --corpus-only --configs or-opy,or-opy-size,wk,wk-size,opy-size,opy-size-strict
python bench/p3/bench3.py time   --pass A --tier T0,T1 --rounds 30 --warmup 5
python bench/p3/bench3.py time   --pass A --tier T2,T3 --rounds 30 --warmup 5
python bench/p3/bench3.py time   --pass A --tier T0,T1 --rounds 30 --warmup 5 --unpinned
python bench/p3/bench3.py corpus-time --pass A --rounds 20 --warmup 3
python bench/p3/bench3.py mem    --pass A --rounds 5
python bench/p3/bench3.py hval   --pass A --rounds 30
python bench/p3/bench3.py warm   --pass A --corpus
python bench/p3/bench3.py dx     --pass A
python bench/p3/bench3.py seal   --pass A
python bench/p3/report3.py --pass A
```

Pass B repeats the timing phases (`time` ×3, `corpus-time`, `mem`, `hval`, `warm`, `dx`) after its
own `env` and `verify`. Code size and behaviour are deterministic, so they are checked to be
identical between passes rather than re-analysed. Then:

```
python bench/p3/report3.py --pass A --pass B
```

The 2026-12-12 baseline adds the language-server supplement (METHODOLOGY 11), run after both
passes and sealed on its own:

```
python bench/p3/bench3.py dx-lsp --pass S1
python bench/p3/bench3.py dx-lsp --pass S2
python bench/p3/bench3.py seal   --pass S1
python bench/p3/bench3.py seal   --pass S2
python bench/p3/report3.py --pass A --pass B --supplement S1 --supplement S2
```

Notes:
- The order is fixed: timing runs after verify, because each timed run's output hash is
  checked against the hash verify recorded.
- Seeds: by default each phase of each pass gets its own seed, the CRC-32 of "pass:phase",
  and it is recorded in the phase's first line.
