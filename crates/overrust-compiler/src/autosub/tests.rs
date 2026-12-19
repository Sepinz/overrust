use super::*;

/// A lowering of nothing, with `n` functions called twice each.
fn lowered(n: usize) -> Lowered {
    let mut l = crate::lower::lower(
        &overrust_syntax::ast::Ast::default(),
        &mut overrust_syntax::Interner::new(),
        &overrust_syntax::SourceMap::new(),
        &mut Diagnostics::new(),
    );
    l.auto = (0..n)
        .map(|fi| AutoFn {
            fi,
            calls: 2,
            sub: None,
            live: false,
            raw: false,
            hot: false,
            span: (0, 0),
            params: 1,
        })
        .collect();
    l
}

#[test]
fn the_compilations_are_bounded_whatever_the_candidates() {
    // No set ever saves an element: every set is split, down to single
    // functions, until the bound.
    for n in [1, 7, 100, 200, 1000] {
        let mut builds = 0;
        let mut st = State {
            codes: Vec::new(),
            best: 0,
            deepest: 0,
            chosen: AutoSubs::default(),
            trials: 0,
        };
        st.settle((0..n).collect(), &mut |_, _| {
            builds += 1;
            Some((
                Diagnostics::new(),
                lowered(n),
                Program::default(),
                Program::default(),
            ))
        });
        assert!(st.chosen.is_empty());
        assert!(builds <= MAX_TRIALS, "{n} candidates: {builds} builds");
    }
}

#[test]
fn raw_control_hot_calls_and_single_calls_are_never_tried() {
    let mut builds = 0;
    choose(|_, _| {
        builds += 1;
        let mut l = lowered(3);
        l.auto[0].raw = true;
        l.auto[1].hot = true;
        l.auto[2].calls = 1;
        Some((
            Diagnostics::new(),
            l,
            Program::default(),
            Program::default(),
        ))
    });
    assert_eq!(builds, 1, "only the probe");
}

#[test]
fn a_program_that_does_not_lower_tries_nothing() {
    let mut builds = 0;
    let made = choose(|_, _| {
        builds += 1;
        None
    });
    assert!(made.is_empty());
    assert_eq!(builds, 1, "only the probe");
}
