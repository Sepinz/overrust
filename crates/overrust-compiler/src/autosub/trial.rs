//! The compilations F2 compares ([`super::choose`]): the program lowered
//! with a set of functions made subroutines, folded, allocated and
//! finished as `compile_full` makes it, with what it says.

use super::{Build, Trial};
use crate::{Options, analysis, lower};
use overrust_syntax::ast::Ast;
use overrust_syntax::{Diagnostic, Diagnostics, Interner, SourceMap, Span};
use overrust_workshop::Program;
use overrust_workshop::count::count;

/// `with`, its functions made subroutines as F2 chose them for `ast`
/// (`--goal size`, a build that is not a test's). `said` is what the
/// compilation said so far: each trial starts from it.
pub(crate) fn auto_subs(
    ast: &Ast,
    int: &mut Interner,
    sm: &SourceMap,
    opts: &Options,
    with: lower::With,
    said: &Diagnostics,
) -> lower::With {
    let auto = super::choose(|auto_subs, build| {
        let mut d = said.clone();
        let probe = matches!(build, Build::Probe);
        let w = lower::With {
            auto_subs,
            account: probe || with.account,
            ..with
        };
        if probe {
            let lowered = lower::lower_with_test(ast, int, sm, &mut d, w);
            let none = Program::default();
            return (!d.has_errors()).then(|| (d, lowered, none.clone(), none));
        }
        trial(ast, int, sm, opts, w, d)
    });
    lower::With {
        auto_subs: auto,
        ..with
    }
}

/// Compiles `ast` lowered with `with` to its final IR, as `compile_full`
/// does up to its analysis: what it said (from `diags`), the lowering, the
/// program, and the program as it was before outlining; `None` if anything
/// is an error.
fn trial(
    ast: &Ast,
    int: &mut Interner,
    sm: &SourceMap,
    opts: &Options,
    with: lower::With,
    mut diags: Diagnostics,
) -> Trial {
    let mut lowered = lowered(ast, int, sm, opts, with, &mut diags)?;
    let mut prog = std::mem::take(&mut lowered.b.prog);
    prog.rules = std::mem::take(&mut lowered.rules);
    prog.mode_rules = lowered.mode_rules;
    prog.subroutine_names = lowered.subroutine_names.clone();
    // Analysis on, for the program before outlining (it adds no warning
    // here: it runs in `compile_full`).
    let on = Options {
        analysis: analysis::Level::Default,
        ..*opts
    };
    let pooled = crate::temps::pooled(&lowered, opts);
    // Hoisted first: only the build given out weighs it against the
    // program unhoisted and hoisted after outlining (`fewest_hoisted`),
    // which costs an outlining run, a hoisting run and three finishes,
    // and could make a trial's findings depend on which of the three it
    // kept rather than on its set of subroutines.
    let whole = crate::finish_passes(&mut prog, &on, &mut diags, Some(&pooled), false);
    limits(&prog, &lowered, &mut diags);
    let whole = whole.unwrap_or_else(|| prog.clone());
    findings(&whole, &lowered, opts, &mut diags);
    (!diags.has_errors()).then_some((diags, lowered, prog, whole))
}

/// [`trial`]'s lowering, folded, checked and allocated as `compile_full`
/// makes it (`None`: an error was said).
fn lowered(
    ast: &Ast,
    int: &mut Interner,
    sm: &SourceMap,
    opts: &Options,
    with: lower::With,
    diags: &mut Diagnostics,
) -> Option<lower::Lowered> {
    let mut lowered = lower::lower_with_test(ast, int, sm, diags, with);
    if diags.has_errors() {
        return None;
    }
    if opts.optimize && opts.passes.fold() {
        crate::opt::optimize(
            &mut lowered.b,
            &mut lowered.rules,
            opts.experimental.with_passes(opts.passes),
        );
    }
    crate::temps::locals(&mut lowered, opts);
    crate::leftcheck::global_rules(&lowered, opts.unshipped, diags);
    crate::check_event_values(&lowered, diags);
    crate::leftcheck::run(&lowered, int, diags);
    if diags.has_errors() {
        return None;
    }
    crate::alloc::allocate(&mut lowered, int, opts.isolate_locals, diags);
    (!diags.has_errors()).then_some(lowered)
}

/// The limits `compile_full` checks, on [`trial`]'s program: a set of
/// functions made subroutines that brings a rule near the size limit says
/// W0503, which the program without them does not (the codes differ:
/// refused); over the element limit it is an error.
fn limits(prog: &Program, lowered: &lower::Lowered, diags: &mut Diagnostics) {
    crate::check_rule_sizes(prog, &lowered.allows, diags);
    if crate::over_element_limit(count(prog).elements) {
        diags.push(Diagnostic::error(
            "E0501",
            "over the Workshop's element limit",
            Span::DUMMY,
        ));
    }
}

/// What the analysis finds (W06xx) of [`trial`]'s program `whole`, said as
/// `compile_full` says it: a function made a subroutine must not make a
/// finding appear or vanish.
fn findings(whole: &Program, lowered: &lower::Lowered, opts: &Options, diags: &mut Diagnostics) {
    if opts.analysis == analysis::Level::Off {
        return;
    }
    let declared = |list: &[lower::VarInfo]| {
        let mut v = vec![false; lower::TEST_ROOM];
        for g in list {
            if let Some(x) = v.get_mut(usize::from(g.idx.0)) {
                *x = true;
            }
        }
        v
    };
    analysis::run(
        &crate::finish_whole(whole.clone(), opts, true),
        analysis::Input {
            level: opts.analysis,
            tick_budget: opts.tick_budget,
            simulate: opts.simulate,
            user_globals: Some(declared(&lowered.globals)),
            user_players: Some(declared(&lowered.players)),
            allows: &lowered.allows,
            stretches: opts.stretches,
            written_by_tests: Vec::new(),
        },
        diags,
    );
}
