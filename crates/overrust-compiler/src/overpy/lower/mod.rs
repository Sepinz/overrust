//! OverPy syntax tree → Workshop IR.
//!
//! Declarations are read first (variables, subroutines, enums, macros),
//! then each rule and `def` is lowered in source order. Names resolve, in
//! order: lambda variables, built-in names (`eventPlayer`, `true`), global
//! variables (declared, or the default names `A`…`DX`), macros, enums.
//!
//! `goto`, labels and `switch` jump by counting actions: they are lowered
//! with placeholder `Skip`s and patched once the rule's layout is known.
//! Such a rule keeps its exact layout through the optimiser
//! (`Special::counted_jumps`).

mod call;
mod compressed;
mod debug;
mod expr;
mod jumps;
mod rule_names;
mod settings;
mod tags;
mod translations;
mod widths;

use super::ast::{self, Annotation, E, Item, MacroBody, S, SettingsBody};
use super::names::{Names, names};
use super::pre::Options as PreOptions;
use overrust_catalog::{ActionId, BaseTy, EnumId, Ty, ValueId, catalog};
use overrust_syntax::{Diagnostic, Diagnostics, FxHashMap, SourceMap, Span};
use overrust_workshop::build::Builder;
use overrust_workshop::ir::Src;
use overrust_workshop::ir::{EventHeader, Expr, ExprId, Rule, Stmt, SubIdx, VarIdx, VarScope};
use overrust_workshop::{Program, Special};

/// An enum member: its name and its value (`None` counts on from the last).
type Member = (Box<str>, Option<ast::Expr>);

pub(crate) const VARS: usize = 128;

/// A declared macro.
#[derive(Clone, Debug)]
pub(crate) struct Macro {
    receiver: Option<Box<str>>,
    params: Option<Vec<Box<str>>>,
    body: MacroBody,
    span: Span,
    /// The default of each parameter, in order.
    defaults: Vec<Option<ast::Expr>>,
}

pub struct Lower<'a> {
    pub b: Builder,
    diags: &'a mut Diagnostics,
    n: &'static Names,
    sp: &'static Special,
    globals: FxHashMap<Box<str>, VarIdx>,
    players: FxHashMap<Box<str>, VarIdx>,
    subs: FxHashMap<Box<str>, SubIdx>,
    gused: [bool; VARS],
    pused: [bool; VARS],
    sused: [bool; VARS],
    enums: FxHashMap<Box<str>, Vec<Member>>,
    /// Expressions evaluated for the settings block (`settings.rs`).
    settings_steps: u32,
    macros: FxHashMap<Box<str>, Vec<Macro>>,
    /// Names bound to the current array element, innermost last.
    lambdas: Vec<(Box<str>, Option<Box<str>>)>,
    /// Macro and enum expansion depth (a macro that uses itself).
    depth: u32,
    /// Jump placeholders of the rule being lowered.
    jumps: jumps::Jumps,
    /// Whether the rule being lowered is a subroutine (`return` there is
    /// `Abort` all the same).
    in_loop: u32,
    /// The `@Condition`s of the rule being lowered (`RULE_CONDITION`).
    rule_conds: Vec<ast::Expr>,
    /// `#!setupTags` is on.
    setup_tags: bool,
    /// `#!translations` was given: translated strings are accepted.
    translating: bool,
    /// `__script__` macros were run: one left is not a whole macro body.
    scripts: bool,
    /// The table they are written with, when its language is listed.
    translation: Option<&'a crate::po::Translation>,
    /// The tables they are chosen among for each player, those whose
    /// languages are listed (`--per-player-language`).
    per_player: Option<crate::viewer::PerPlayer>,
    /// The choice of `per_player` being built (`Lower::per_viewer`).
    lang: Option<usize>,
    /// W0438 was reported.
    per_player_noted: bool,
    /// `HudPosition.ACTUALLY_LEFT` was read in the current statement: a
    /// HUD it positions gets OverPy's padding (see `push_action`).
    actually_left: bool,
    /// Off after `#!disableOptimizations`: an update at an array index is
    /// written out as a Set, as OverPy writes it (see `written_out`).
    optimizations: bool,
    /// The last directive read in the current block: it holds after a `do`
    /// or a `switch` (see `after_body`).
    directive: Option<bool>,
    /// Blocks being written inside one another; 1 in a rule's own.
    nested: u32,
}

/// Default variable names: `A`…`Z`, then `AA`…`DX` (indices 0…127).
pub(crate) fn default_index(name: &str) -> Option<u16> {
    let b = name.as_bytes();
    match b {
        [c] if c.is_ascii_uppercase() => Some((c - b'A') as u16),
        [a, c] if a.is_ascii_uppercase() && c.is_ascii_uppercase() => {
            let i = 26 + (a - b'A') as u16 * 26 + (c - b'A') as u16;
            (i < VARS as u16).then_some(i)
        }
        _ => None,
    }
}

/// Compiles the items of an OverPy program.
pub fn lower<'a>(
    items: &[Item],
    options: &PreOptions,
    tables: crate::viewer::Tables<'a>,
    sm: &SourceMap,
    diags: &'a mut Diagnostics,
) -> Program {
    use crate::viewer::Tables;
    let (translation, per_player) = match (options.translations.as_ref(), tables) {
        (None, _) => (None, None),
        (Some((langs, span)), Tables::PerPlayer(pp)) => (
            None,
            Some(translations::per_player(langs, *span, pp, diags)),
        ),
        (Some((langs, span)), Tables::One(t)) => {
            (translations::choose(langs, *span, Some(t), diags), None)
        }
        (Some((langs, span)), Tables::None) => {
            (translations::choose(langs, *span, None, diags), None)
        }
    };
    let mut l = Lower {
        b: Builder::new(),
        diags,
        n: names(),
        sp: Special::get(),
        globals: FxHashMap::default(),
        players: FxHashMap::default(),
        subs: FxHashMap::default(),
        gused: [false; VARS],
        pused: [false; VARS],
        sused: [false; VARS],
        enums: FxHashMap::default(),
        settings_steps: 0,
        macros: FxHashMap::default(),
        lambdas: Vec::new(),
        depth: 0,
        jumps: jumps::Jumps::default(),
        in_loop: 0,
        rule_conds: Vec::new(),
        setup_tags: options.setup_tags,
        translating: options.translations.is_some(),
        scripts: options.scripts,
        translation,
        per_player,
        lang: None,
        per_player_noted: false,
        actually_left: false,
        optimizations: true,
        directive: None,
        nested: 0,
    };
    l.declarations(items, options);
    if options.setup_tags {
        l.declare_var(false, tags::VAR, None, Span::new(0, 0));
    }
    // OverPy's helper functions, after the program's own macros (which
    // win on a name clash).
    for it in super::prelude::macros() {
        if let Item::Macro {
            receiver,
            name,
            params,
            defaults,
            body,
            span,
        } = it
        {
            l.macros.entry(name).or_default().push(Macro {
                receiver,
                params,
                body,
                span,
                defaults,
            });
        }
    }
    let mut rules: Vec<Rule> = l.setup_tags_rule().into_iter().collect();
    rules.extend(l.initializers(items));
    // Rules and subroutines alike are named by the template (`[prefix]
    // name` without one).
    let template = rule_names::Template::read(options.rule_template.as_ref(), l.diags);
    let mut namer = rule_names::Namer::new(template, &options.root_dir);
    let mut prefix: Option<Box<str>> = None;
    for it in items {
        let (title, annotations, body, span, sub) = match it {
            Item::RulePrefix(p) => {
                prefix = p.clone();
                continue;
            }
            Item::Optimizations(on) => {
                l.optimizations = *on;
                continue;
            }
            Item::Rule {
                name,
                annotations,
                body,
                span,
            } => (l.rule_name(name), annotations, body, span, None),
            Item::Def {
                name,
                annotations,
                body,
                span,
            } => {
                let idx = l.sub(name, *span);
                let title = annotations
                    .iter()
                    .find(|a| &*a.name == "Name")
                    .and_then(|a| a.value.as_ref())
                    .map(|v| l.rule_name(v))
                    // Observed: a `def` without `@Name` is "Subroutine name".
                    .unwrap_or_else(|| format!("Subroutine {name}"));
                (title, annotations, body, span, Some(idx))
            }
            _ => continue,
        };
        let has = |n: &str| annotations.iter().any(|a| &*a.name == n);
        let file = sm.lookup(span.lo).map_or("", |f| sm.file(f).name.as_str());
        let rule = rule_names::Rule {
            name: &title,
            prefix: prefix.as_deref(),
            delimiter: has("Delimiter"),
            file,
        };
        if has("NewPage") {
            // Observed: `@NewPage` starts the rule on a new page of the
            // editor's rule list (100 rules) with empty disabled rules, a
            // whole page when it is the first rule. They are named with
            // the template as rules without a name.
            let pad = match rules.len() % 100 {
                0 if !rules.is_empty() => 0,
                n => 100 - n,
            };
            let filler = namer.name(
                &rule_names::Rule {
                    name: "",
                    delimiter: false,
                    ..rule
                },
                l.diags,
            );
            rules.extend((0..pad).map(|_| l.page_filler(filler.clone())));
        }
        let name = namer.name(&rule, l.diags);
        if let Some(r) = l.rule(name, annotations, body, *span, sub) {
            rules.push(r);
        }
    }
    let mut settings = None;
    let mut first = None;
    for item in items {
        if let Item::Settings(body, span) = item {
            if first.is_some() {
                l.err("E0974", "a program has one `settings` block", *span);
                continue;
            }
            first = Some(*span);
            // A file not read: `read` reported why.
            if let SettingsBody::Inline(e) = body {
                settings = l.settings_text(e, &options.extensions);
            }
        }
    }
    let has_settings = items.iter().any(|i| matches!(i, Item::Settings(..)));
    if !options.extensions.is_empty() && !has_settings {
        l.diags.push(
            Diagnostic::warning(
                "W0901",
                format!(
                    "extensions ({}) need a `settings` block to be written in: OverPy leaves them out too",
                    options.extensions.join(", ")
                ),
                Span::DUMMY,
            )
            .with_note("OverPy compatibility: see docs/overpy.md"),
        );
    }
    let mut prog = std::mem::take(&mut l.b.prog);
    prog.rules = rules;
    prog.settings = settings;
    prog.element_comments = options.debug_element_count;
    let names_of = |m: &FxHashMap<Box<str>, VarIdx>, used: &[bool; VARS]| {
        let mut v: Vec<Option<String>> = vec![None; VARS];
        for (n, i) in m {
            if used[i.0 as usize] {
                v[i.0 as usize] = Some(n.to_string());
            }
        }
        while v.last() == Some(&None) {
            v.pop();
        }
        v
    };
    prog.global_names = names_of(&l.globals, &l.gused);
    prog.player_names = names_of(&l.players, &l.pused);
    let mut subs: Vec<Option<String>> = vec![None; VARS];
    for (n, i) in &l.subs {
        subs[i.0 as usize] = Some(n.to_string());
    }
    while subs.last() == Some(&None) {
        subs.pop();
    }
    prog.subroutine_names = subs;
    prog
}

impl Lower<'_> {
    fn err(&mut self, code: &'static str, msg: impl Into<String>, span: Span) {
        self.diags.push(Diagnostic::error(code, msg, span));
    }

    fn warn(&mut self, code: &'static str, msg: impl Into<String>, span: Span) {
        self.diags.push(Diagnostic::warning(code, msg, span));
    }

    fn val(&self, ident: &str) -> ValueId {
        catalog().must_value(ident)
    }

    fn act(&self, ident: &str) -> ActionId {
        catalog().must_action(ident)
    }

    fn lit(&mut self, en: &str, ident: &str) -> ExprId {
        let c = catalog();
        let e = c.enum_by_name(en).expect("catalog enum");
        let v = c.enum_(e).variant(ident).expect("catalog variant");
        self.b.literal(e, v)
    }

    // ----- declarations -----

    /// `globalvar x = v` / `playervar p = v`: as OverPy writes them, one
    /// rule for the globals and one for the players, before all others.
    fn initializers(&mut self, items: &[Item]) -> Vec<Rule> {
        let mut out = Vec::new();
        for (player, title, event) in [
            (false, "Initialize global variables", "global"),
            (true, "Initialize player variables", "eachPlayer"),
        ] {
            let mut body = Vec::new();
            let mut at = None;
            for it in items {
                let Item::Var {
                    player: p,
                    name,
                    init: Some(v),
                    span,
                    ..
                } = it
                else {
                    continue;
                };
                // Variables start as 0: like OverPy, `= null` and `= 0` set
                // nothing (observed with `bench/opy_eval.js`).
                let zero = match &v.k {
                    E::Name(n) => &**n == "null",
                    E::Num(x) => *x == 0.0,
                    _ => false,
                };
                if *p != player || zero {
                    continue;
                }
                at.get_or_insert(*span);
                let name = ast::Expr {
                    k: E::Name(name.clone()),
                    span: *span,
                };
                let target = if player {
                    let ep = ast::Expr {
                        k: E::Name("eventPlayer".into()),
                        span: *span,
                    };
                    ast::Expr {
                        k: E::Member(
                            Box::new(ep),
                            match &name.k {
                                E::Name(n) => n.clone(),
                                _ => unreachable!(),
                            },
                        ),
                        span: *span,
                    }
                } else {
                    name
                };
                body.push(ast::Stmt {
                    k: S::Assign {
                        target,
                        op: "",
                        value: v.clone(),
                    },
                    span: *span,
                });
            }
            let Some(span) = at else { continue };
            let ev = Annotation {
                name: "Event".into(),
                value: Some(ast::Expr {
                    k: E::Name(event.into()),
                    span,
                }),
                span,
            };
            if let Some(r) = self.rule(title.to_string(), &[ev], &body, span, None) {
                out.push(r);
            }
        }
        out
    }

    fn declarations(&mut self, items: &[Item], options: &PreOptions) {
        let mut redeclared: Vec<(String, Span)> = options
            .redefined
            .iter()
            .map(|(n, sp)| (format!("`#!define {n}`"), *sp))
            .collect();
        // Explicit indices first, so that undeclared slots are known.
        for it in items {
            match it {
                Item::Var {
                    player,
                    name,
                    index: Some(i),
                    span,
                    ..
                } => self.declare_var(*player, name, Some(*i), *span),
                Item::Subroutine {
                    name,
                    index: Some(i),
                    span,
                } => self.declare_sub(name, Some(*i), *span),
                _ => {}
            }
        }
        for it in items {
            match it {
                Item::Var {
                    player,
                    name,
                    index: None,
                    span,
                    ..
                } => self.declare_var(*player, name, None, *span),
                Item::Subroutine {
                    name,
                    index: None,
                    span,
                } => self.declare_sub(name, None, *span),
                Item::Def { name, span, .. } if !self.subs.contains_key(name) => {
                    self.declare_sub(name, None, *span)
                }
                Item::Enum {
                    name,
                    members,
                    span,
                } => {
                    if self.enums.insert(name.clone(), members.clone()).is_some() {
                        redeclared.push((format!("enum `{name}`"), *span));
                    }
                }
                Item::Macro {
                    receiver,
                    name,
                    params,
                    defaults,
                    body,
                    span,
                } => {
                    let all = self.macros.entry(name.clone()).or_default();
                    if all.iter().any(|m| m.receiver == *receiver) {
                        // OverPy refuses this even with
                        // `#!allowMacroRedeclaration` (observed).
                        self.diags.push(
                            Diagnostic::error(
                                "E0976",
                                format!("the macro `{name}` is already declared"),
                                *span,
                            )
                            .with_help("give the macro another name, or use `#!define` with `#!allowMacroRedeclaration`"),
                        );
                    }
                    all.push(Macro {
                        receiver: receiver.clone(),
                        params: params.clone(),
                        body: body.clone(),
                        span: *span,
                        defaults: defaults.clone(),
                    });
                }
                _ => {}
            }
        }
        let allowed = options
            .ignored
            .iter()
            .any(|(d, _)| d == "allowMacroRedeclaration");
        if !allowed {
            for (what, span) in redeclared {
                self.diags.push(
                    Diagnostic::error("E0976", format!("{what} is declared a second time"), span)
                        .with_help("add `#!allowMacroRedeclaration` to let the later one replace it, as OverPy does"),
                );
            }
        }
    }

    fn declare_var(&mut self, player: bool, name: &str, index: Option<u32>, span: Span) {
        let (map, used) = if player {
            (&mut self.players, &mut self.pused)
        } else {
            (&mut self.globals, &mut self.gused)
        };
        if map.contains_key(name) {
            return;
        }
        let i = match index {
            Some(i) if (i as usize) < VARS => i as usize,
            Some(_) => {
                self.err("E0920", "variable index must be 0 to 127", span);
                return;
            }
            None => match first_free(used, map) {
                Some(i) => i,
                None => {
                    self.err("E0921", "more than 128 variables", span);
                    return;
                }
            },
        };
        used[i] = true;
        map.insert(name.into(), VarIdx(i as u16));
        let what = if player {
            "player variable"
        } else {
            "global variable"
        };
        self.named(what, name, span);
    }

    /// Notes that the source gives `name` to a variable or subroutine at
    /// `span`: whether the Workshop takes it is checked as for Workshop
    /// text (E0302, `Reading::names`).
    fn named(&mut self, what: &'static str, name: &str, span: Span) {
        self.b
            .prog
            .reading
            .names
            .push(overrust_workshop::ir::NameRead {
                what,
                name: name.to_string(),
                at: span,
            });
    }

    fn declare_sub(&mut self, name: &str, index: Option<u32>, span: Span) {
        if self.subs.contains_key(name) {
            return;
        }
        let i = match index {
            Some(i) if (i as usize) < VARS => i as usize,
            Some(_) => {
                self.err("E0920", "subroutine index must be 0 to 127", span);
                return;
            }
            None => match (0..VARS).find(|&i| !self.sused[i]) {
                Some(i) => i,
                None => {
                    self.err("E0921", "more than 128 subroutines", span);
                    return;
                }
            },
        };
        self.sused[i] = true;
        self.subs.insert(name.into(), SubIdx(i as u8));
        self.named("subroutine", name, span);
    }

    fn sub(&mut self, name: &str, span: Span) -> SubIdx {
        if let Some(&i) = self.subs.get(name) {
            return i;
        }
        self.declare_sub(name, None, span);
        self.subs.get(name).copied().unwrap_or(SubIdx(0))
    }

    /// A global variable by name, allocating a default name on first use.
    fn global(&mut self, name: &str) -> Option<VarIdx> {
        if let Some(&i) = self.globals.get(name) {
            return Some(i);
        }
        let d = default_index(name)?;
        let i = if self.gused[d as usize] {
            first_free(&self.gused, &self.globals)?
        } else {
            d as usize
        };
        self.gused[i] = true;
        self.globals.insert(name.into(), VarIdx(i as u16));
        Some(VarIdx(i as u16))
    }

    fn player(&mut self, name: &str) -> Option<VarIdx> {
        if let Some(&i) = self.players.get(name) {
            return Some(i);
        }
        let d = default_index(name)?;
        let i = if self.pused[d as usize] {
            first_free(&self.pused, &self.players)?
        } else {
            d as usize
        };
        self.pused[i] = true;
        self.players.insert(name.into(), VarIdx(i as u16));
        Some(VarIdx(i as u16))
    }

    // ----- rules -----

    fn rule_name(&mut self, e: &ast::Expr) -> String {
        match &e.k {
            E::Str { text, .. } => text.replace("{{", "{").replace("}}", "}"),
            _ => {
                self.err("E0922", "a rule name must be a string", e.span);
                String::new()
            }
        }
    }

    /// An empty disabled rule that `@NewPage` adds before a rule.
    fn page_filler(&self, name: String) -> Rule {
        Rule {
            name,
            event: EventHeader::Global(self.n.events["global"]),
            conditions: Vec::new(),
            actions: Vec::new(),
            disabled: true,
            origin: None,
        }
    }

    fn rule(
        &mut self,
        name: String,
        annotations: &[Annotation],
        body: &[ast::Stmt],
        span: Span,
        sub: Option<SubIdx>,
    ) -> Option<Rule> {
        let c = catalog();
        let mut event = self.n.events.get("global").copied();
        let mut team: Box<str> = "All".into();
        let mut filter: Box<str> = "All".into();
        let mut conditions = Vec::new();
        let mut disabled = false;
        self.rule_conds.clear();
        for a in annotations {
            match &*a.name {
                "Event" => {
                    let word = a.value.as_ref().and_then(word);
                    match word.and_then(|w| self.n.events.get(w).copied()) {
                        Some(e) => event = Some(e),
                        None => self.err("E0923", "unknown rule event", a.span),
                    }
                }
                "Team" => match a.value.as_ref().map(|v| &v.k) {
                    Some(E::Num(n)) if *n == 1.0 || *n == 2.0 => team = format!("Team {n}").into(),
                    Some(E::Name(n)) if &**n == "all" => team = "All".into(),
                    _ => self.err("E0924", "`@Team` takes 1, 2 or all", a.span),
                },
                "Slot" => match a.value.as_ref().map(|v| &v.k) {
                    Some(E::Num(n)) if (0.0..12.0).contains(n) => {
                        filter = format!("Slot {n}").into()
                    }
                    _ => self.err("E0925", "`@Slot` takes a slot number 0 to 11", a.span),
                },
                "Hero" if a.value.as_ref().and_then(word) == Some("all") => filter = "All".into(),
                "Hero" => match a.value.as_ref().and_then(word).and_then(hero_by_word) {
                    Some(h) => filter = h.into(),
                    None => self.err("E0926", "unknown hero", a.span),
                },
                "Condition" => {
                    if let Some(v) = &a.value {
                        self.rule_conds.push(v.clone());
                        let e = self.expr(v, Ty::BOOL);
                        conditions.push(self.condition(e));
                    }
                }
                "Disabled" => disabled = true,
                "Name" | "Delimiter" | "SuppressWarnings" | "NewPage" => {}
                other => self.warn("W0903", format!("unknown annotation `@{other}`"), a.span),
            }
        }
        self.jumps = jumps::Jumps::default();
        let mut actions = self.block(body);
        self.patch_jumps(&mut actions);
        let event = match sub {
            Some(s) => EventHeader::Subroutine(s),
            None => {
                let ev = event?;
                if c.event(ev).player {
                    EventHeader::Player {
                        event: ev,
                        team,
                        player: filter,
                    }
                } else {
                    EventHeader::Global(ev)
                }
            }
        };
        if let EventHeader::Player { event: ev, .. } | EventHeader::Global(ev) = &event {
            self.warn_event_values(*ev, &conditions, &actions, span);
        }
        Some(Rule {
            name,
            event,
            conditions,
            actions,
            disabled,
            origin: Some(span),
        })
    }

    /// Values that belong to another event (`attacker` in an `eachPlayer`
    /// rule): the Workshop accepts them, but they have no value there.
    /// OverPy refuses them; OverRust warns, once per value and rule. Only
    /// events with no damage, healing or knockback pair are checked.
    fn warn_event_values(
        &mut self,
        ev: overrust_catalog::EventId,
        conds: &[ExprId],
        actions: &[Stmt],
        span: Span,
    ) {
        const EVENTS: &[&str] = &[
            "ongoing_global",
            "ongoing_each_player",
            "player_joined_match",
            "player_left_match",
        ];
        const VALUES: &[&str] = &[
            "attacker",
            "victim",
            "healer",
            "healee",
            "event_damage",
            "event_healing",
            "event_was_critical_hit",
            "event_was_health_pack",
            "event_was_environment",
            "event_ability",
            "event_direction",
        ];
        let c = catalog();
        let ev = c.event(ev);
        if !EVENTS.contains(&ev.ident) {
            return;
        }
        let mut found: Vec<ValueId> = Vec::new();
        let mut stack: Vec<ExprId> = conds.to_vec();
        let mut stmts: Vec<&Stmt> = actions.iter().collect();
        while let Some(s) = stmts.pop() {
            match s {
                Stmt::Action { args, .. } => stack.extend(args.iter().copied()),
                Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    ..
                } => {
                    stack.push(*cond);
                    stmts.extend(then);
                    for (c, b) in elifs {
                        stack.push(*c);
                        stmts.extend(b);
                    }
                    stmts.extend(els.iter().flatten());
                }
                Stmt::While { cond, body, .. } => {
                    stack.push(*cond);
                    stmts.extend(body);
                }
                Stmt::For {
                    player,
                    start,
                    stop,
                    step,
                    body,
                    ..
                } => {
                    stack.extend(player.iter().copied());
                    stack.extend([*start, *stop, *step]);
                    stmts.extend(body);
                }
            }
        }
        while let Some(e) = stack.pop() {
            match self.b.get(e) {
                Expr::Value(v, args) => {
                    if VALUES.contains(&c.value(*v).ident) && !found.contains(v) {
                        found.push(*v);
                    }
                    stack.extend(args.iter().copied());
                }
                Expr::Player(p, _) => stack.push(*p),
                _ => {}
            }
        }
        for v in found {
            self.warn(
                "W0910",
                format!(
                    "`{}` has no value in `{}` rules (OverPy refuses it)",
                    c.value(v).wname,
                    ev.wname
                ),
                span,
            );
        }
    }

    /// A rule condition: comparisons as they are, anything else `!= False`
    /// (as OverPy writes it).
    fn condition(&mut self, e: ExprId) -> ExprId {
        if let Expr::Value(v, _) = self.b.get(e)
            && *v == self.sp.compare
        {
            return e;
        }
        let f = self.b.bool(false);
        self.b.compare(e, "Ne", f)
    }

    // ----- statements -----

    fn block(&mut self, body: &[ast::Stmt]) -> Vec<Stmt> {
        // Observed: a directive in a block holds to the block's end.
        let before = (self.optimizations, self.directive);
        let out = self.open_block(body);
        (self.optimizations, self.directive) = before;
        out
    }

    /// The body of a `do`: its directives hold after it (observed).
    fn do_block(&mut self, body: &[ast::Stmt]) -> Vec<Stmt> {
        let before = (self.optimizations, self.directive.take());
        let out = self.open_block(body);
        self.after_body(before);
        out
    }

    /// After a `do` or a `switch`: the last directive read in it holds, else
    /// the setting `before` it.
    fn after_body(&mut self, before: (bool, Option<bool>)) {
        match self.directive {
            Some(on) => self.optimizations = on,
            None => (self.optimizations, self.directive) = before,
        }
    }

    /// Writes a block without setting back what its directives changed.
    fn open_block(&mut self, body: &[ast::Stmt]) -> Vec<Stmt> {
        self.nested += 1;
        let mut out = Vec::new();
        let first = body.iter().position(|s| !s.is_directive());
        for (i, s) in body.iter().enumerate() {
            self.stmt(s, &mut out, Some(i) == first && self.depth == 0);
        }
        self.nested -= 1;
        out
    }

    /// A catalog action by ident (one the catalog is known to have).
    fn named_action(&mut self, ident: &str, args: Vec<ExprId>) -> Stmt {
        let id = catalog().action_by_ident(ident).expect("catalog action");
        self.action(id, args)
    }

    /// `RULE_CONDITION`: the rule's conditions, all of them.
    pub(super) fn rule_condition(&mut self) -> ExprId {
        let conds = self.rule_conds.clone();
        let mut acc: Option<ExprId> = None;
        for c in &conds {
            // Observed: the conditions as written (no `!= False`).
            let e = self.expr(c, Ty::BOOL);
            acc = Some(match acc {
                None => e,
                Some(a) => {
                    let and = self.sp.and;
                    self.b.value(and, &[a, e])
                }
            });
        }
        acc.unwrap_or_else(|| self.b.bool(true))
    }

    fn action(&mut self, id: ActionId, args: Vec<ExprId>) -> Stmt {
        Stmt::Action {
            id,
            args: args.into(),
            disabled: false,
            comment: None,
            src: Src::NONE,
        }
    }

    fn stmt(&mut self, s: &ast::Stmt, out: &mut Vec<Stmt>, first: bool) {
        self.actually_left = false;
        match &s.k {
            S::Expr(e) => self.expr_stmt(e, out),
            S::Optimizations(on) => {
                self.optimizations = *on;
                self.directive = Some(*on);
            }
            S::Assign { target, op, value } => self.assign(target, op, value, s.span, out),
            S::If {
                cond,
                then,
                elifs,
                els,
            } => {
                if elifs.is_empty()
                    && els.is_none()
                    && let Some(a) = self.condition_jump(cond, then)
                {
                    out.push(self.named_action(a, vec![]));
                    return;
                }
                if elifs.is_empty()
                    && els.is_none()
                    && let Some(ast::Stmt { k: S::Goto(t), .. }) = ast::sole(then)
                    && self.goto_if(cond, t, out)
                {
                    return;
                }
                let cond = self.expr(cond, Ty::BOOL);
                let then = self.block(then);
                let elifs = elifs
                    .iter()
                    .map(|(c, b)| (self.expr(c, Ty::BOOL), self.block(b)))
                    .collect();
                let els = els.as_ref().map(|b| self.block(b));
                out.push(Stmt::If {
                    cond,
                    then,
                    elifs,
                    els,
                    src: Src::NONE,
                });
            }
            S::While(cond, body) => {
                let cond = self.expr(cond, Ty::BOOL);
                self.in_loop += 1;
                let body = self.block(body);
                self.in_loop -= 1;
                out.push(Stmt::While {
                    cond,
                    body,
                    src: Src::NONE,
                });
            }
            S::DoWhile(body, cond) => self.do_while(body, cond, first, out),
            S::For { var, iter, body } => self.for_loop(var, iter, body, s.span, out),
            S::Switch { value, cases } => self.switch(value, cases, s.span, out),
            S::Break => {
                if self.in_loop == 0 && self.jumps.in_switch() {
                    self.switch_break(s.span, out);
                } else {
                    let a = self.sp.r#break;
                    out.push(self.action(a, vec![]));
                }
            }
            S::Continue => {
                let a = self.sp.r#continue;
                out.push(self.action(a, vec![]));
            }
            S::Return => {
                let a = self.sp.abort;
                out.push(self.action(a, vec![]));
            }
            S::Pass => out.push(jumps::Jumps::pass()),
            S::Comment(_) => {}
            S::Goto(target) => self.goto(target, out),
            S::Label(name) => out.push(self.jumps.label(name)),
            S::Del(target) => self.del(target, out),
            S::Annotation(name, _) => self.warn(
                "W0903",
                format!("`@{name}` must be at the start of a rule"),
                s.span,
            ),
        }
    }

    /// `if [not] RULE_CONDITION:` with only `return`, `goto RULE_START` or
    /// `loop()` under it is one action (observed): `Abort If Condition Is
    /// True/False` or `Loop If Condition Is True/False`.
    fn condition_jump(&self, cond: &ast::Expr, then: &[ast::Stmt]) -> Option<&'static str> {
        let (negated, c) = match &cond.k {
            E::Unary("not", c) => (true, &**c),
            _ => (false, cond),
        };
        if !is_name(c, "RULE_CONDITION") && !is_name(c, "ruleCondition") {
            return None;
        }
        let s = ast::sole(then)?;
        let lp = match &s.k {
            S::Return => false,
            S::Goto(t)
                if is_name(t, "RULE_START") && !self.jumps.labels.contains_key("RULE_START") =>
            {
                true
            }
            S::Expr(e) if matches!(&e.k, E::Call(f, a) if a.is_empty() && is_name(f, "loop")) => {
                true
            }
            _ => return None,
        };
        Some(match (lp, negated) {
            (false, false) => "abort_if_condition_is_true",
            (false, true) => "abort_if_condition_is_false",
            (true, false) => "loop_if_condition_is_true",
            (true, true) => "loop_if_condition_is_false",
        })
    }

    fn do_while(&mut self, body: &[ast::Stmt], cond: &ast::Expr, first: bool, out: &mut Vec<Stmt>) {
        if first && is_name(cond, "RULE_CONDITION") {
            let mut b = self.do_block(body);
            b.push(self.named_action("loop_if_condition_is_true", vec![]));
            out.extend(b);
            return;
        }
        if first {
            // At the start of a rule: the body, then `Loop If` (restarts
            // the rule's actions, as OverPy writes it).
            let mut b = self.do_block(body);
            let c = self.expr(cond, Ty::BOOL);
            let a = self.sp.loop_if;
            b.push(self.action(a, vec![c]));
            out.extend(b);
            return;
        }
        // Elsewhere: `while true:` body, then `if not cond: break`.
        self.in_loop += 1;
        let mut b = self.do_block(body);
        self.in_loop -= 1;
        let c = self.expr(cond, Ty::BOOL);
        let not = self.sp.not;
        let nc = self.b.value(not, &[c]);
        let brk = self.sp.r#break;
        let brk = self.action(brk, vec![]);
        b.push(Stmt::If {
            cond: nc,
            then: vec![brk],
            elifs: vec![],
            els: None,
            src: Src::NONE,
        });
        let t = self.b.bool(true);
        out.push(Stmt::While {
            cond: t,
            body: b,
            src: Src::NONE,
        });
    }

    fn for_loop(
        &mut self,
        var: &ast::Expr,
        iter: &ast::Expr,
        body: &[ast::Stmt],
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        let range = match &iter.k {
            E::Call(f, args) if matches!(&f.k, E::Name(n) if &**n == "range") => args,
            _ => {
                self.err("E0927", "`for` loops go over `range(...)`", iter.span);
                return;
            }
        };
        let nums: Vec<ExprId> = range
            .iter()
            .map(|a| self.expr(&a.value, Ty::NUMBER))
            .collect();
        let (start, stop, step) = match nums.as_slice() {
            [stop] => (self.b.num(0.0), *stop, self.b.num(1.0)),
            [start, stop] => (*start, *stop, self.b.num(1.0)),
            [start, stop, step] => (*start, *stop, *step),
            _ => {
                self.err("E0927", "`range` takes 1 to 3 arguments", iter.span);
                return;
            }
        };
        let Some((player, idx)) = self.var_target(var, span) else {
            return;
        };
        self.in_loop += 1;
        let body = self.block(body);
        self.in_loop -= 1;
        out.push(Stmt::For {
            player,
            var: idx,
            start,
            stop,
            step,
            body,
            src: Src::NONE,
        });
    }

    /// A variable written to: `x` (global) or `p.x` (player).
    fn var_target(&mut self, e: &ast::Expr, span: Span) -> Option<(Option<ExprId>, VarIdx)> {
        match &e.k {
            E::Name(n) => match self.global(n) {
                Some(i) => Some((None, i)),
                None => {
                    self.err("E0928", format!("`{n}` is not a global variable"), e.span);
                    None
                }
            },
            E::Member(obj, n) => match self.player(n) {
                Some(i) => {
                    let p = self.expr(obj, Ty::PLAYERS);
                    Some((Some(p), i))
                }
                None => {
                    self.err("E0928", format!("`{n}` is not a player variable"), e.span);
                    None
                }
            },
            _ => {
                self.err("E0929", "only a variable can be assigned to", span);
                None
            }
        }
    }

    fn var_ref(&mut self, player: bool, idx: VarIdx) -> ExprId {
        let scope = if player {
            VarScope::Player
        } else {
            VarScope::Global
        };
        self.b.add(Expr::VarRef(scope, idx))
    }

    /// `target op= value`, `target.append(v)`, `del target[i]`: `op` is
    /// an `Operation` variant (or None for `=`).
    fn write(
        &mut self,
        target: &ast::Expr,
        op: Option<&str>,
        value: ExprId,
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        // Inline macros and defines resolve to their expression first.
        if let Some(t) = self.macro_target(target) {
            return self.write(&t, op, value, span, out);
        }
        let (base, index) = match &target.k {
            E::Index(b, i) => (&**b, Some(&**i)),
            _ => (target, None),
        };
        // `m[i] = v` where `m` is a macro (`macro data.hero = self[0]`).
        if let Some(j) = index
            && let Some(t) = self.macro_target(base)
        {
            let whole = ast::Expr {
                k: E::Index(Box::new(t), Box::new(j.clone())),
                span: target.span,
            };
            return self.write(&whole, op, value, span, out);
        }
        if let (Some(j), E::Index(..)) = (index, &base.k) {
            return self.write_nested(base, j, op, value, span, out);
        }
        if let Some(op) = op
            && !self.optimizations
            && (index.is_some() || self.maybe_a_group(base))
            && let Some(whole) = self.written_out(target, op, value)
        {
            return self.write(target, None, whole, span, out);
        }
        let Some((player, var)) = self.var_target(base, span) else {
            return;
        };
        let index = index.map(|i| self.expr(i, Ty::NUMBER));
        let vr = self.var_ref(player.is_some(), var);
        let mut args = Vec::new();
        if let Some(p) = player {
            args.push(p);
        }
        args.push(vr);
        if let Some(i) = index {
            args.push(i);
        }
        let sp = self.sp;
        let id = match (op, player.is_some(), index.is_some()) {
            (None, false, false) => sp.set_global_var,
            (None, true, false) => sp.set_player_var,
            (None, false, true) => sp.set_global_var_at_index,
            (None, true, true) => sp.set_player_var_at_index,
            (Some(_), false, false) => sp.modify_global_var,
            (Some(_), true, false) => sp.modify_player_var,
            (Some(_), false, true) => sp.modify_global_var_at_index,
            (Some(_), true, true) => sp.modify_player_var_at_index,
        };
        if let Some(op) = op {
            let l = self.lit("Operation", op);
            args.push(l);
        }
        args.push(value);
        out.push(self.action(id, args));
    }

    /// Whether `target` is a player variable of what may be more than one
    /// player: anything but a value of the game that is one.
    fn maybe_a_group(&mut self, target: &ast::Expr) -> bool {
        let E::Member(who, name) = &target.k else {
            return false;
        };
        if self.player(name).is_none() {
            return false;
        }
        let who = self.read(who);
        !matches!(self.b.get(who), Expr::Value(v, _) if catalog().value(*v).ret == Ty::PLAYER)
    }

    /// `target op value` for the array element, or the variable of a group,
    /// `target`, which OverPy writes with a Set under
    /// `#!disableOptimizations` (observed), not one Modify. They differ at
    /// index -1 (a read there gives 0, a Modify reads and writes element 0)
    /// and on a group (the Set works its value out again for each player in
    /// turn, the Modify adds to each player's own). OverPy also writes the Set for the whole
    /// variable of one player or a global, where both do the same; ours
    /// stays the Modify. `None` where OverPy keeps the Modify: a random
    /// player or index, which the Set would pick twice, and `del`.
    fn written_out(&mut self, target: &ast::Expr, op: &str, value: ExprId) -> Option<ExprId> {
        let sp = self.sp;
        let f = match op {
            "Add" => sp.add,
            "Subtract" => sp.subtract,
            "Multiply" => sp.multiply,
            "Divide" => sp.divide,
            "Modulo" => sp.modulo,
            "RaiseToPower" => sp.raise_to_power,
            "Min" => sp.min,
            "Max" => sp.max,
            "AppendToArray" => sp.append_to_array,
            "RemoveFromArrayByValue" => self.val("remove_from_array"),
            _ => return None,
        };
        let cur = self.read(target);
        (!crate::opt::nondeterministic(&self.b, cur)).then(|| self.b.value(f, &[cur, value]))
    }

    /// `target` read as a value; its diagnostics, if any, come from the
    /// write itself.
    fn read(&mut self, target: &ast::Expr) -> ExprId {
        let before = self.diags.list.len();
        let cur = self.expr(target, Ty::ANY);
        self.diags.list.truncate(before);
        cur
    }

    /// `inner[j] op= value` where `inner` is itself an element (`a[i][j]`):
    /// as OverPy writes it, `inner = inner[..j] + [new] + inner[j + 1..]`.
    fn write_nested(
        &mut self,
        inner: &ast::Expr,
        j: &ast::Expr,
        op: Option<&str>,
        value: ExprId,
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        let c = catalog();
        let sp = self.sp;
        let elem = match op {
            None => value,
            Some(op) => {
                let f = match op {
                    "Add" => sp.add,
                    "Subtract" => sp.subtract,
                    "Multiply" => sp.multiply,
                    "Divide" => sp.divide,
                    "Modulo" => sp.modulo,
                    "RaiseToPower" => sp.raise_to_power,
                    "Min" | "Max" if c.value_by_ident(&op.to_lowercase()).is_some() => {
                        c.value_by_ident(&op.to_lowercase()).expect("checked")
                    }
                    _ => {
                        self.err(
                            "E0929",
                            "this operation cannot modify a nested element",
                            span,
                        );
                        return;
                    }
                };
                let a = self.expr(inner, Ty::ANY.array_of());
                let k = self.expr(j, Ty::NUMBER);
                let old = self.b.value(sp.value_in_array, &[a, k]);
                self.b.value(f, &[old, value])
            }
        };
        let (Some(slice), Some(append)) = (
            c.value_by_ident("array_slice"),
            c.value_by_ident("append_to_array"),
        ) else {
            return;
        };
        let a = self.expr(inner, Ty::ANY.array_of());
        let zero = self.b.num(0.0);
        let k = self.expr(j, Ty::NUMBER);
        let head = self.b.value(slice, &[a, zero, k]);
        let one = self.b.value(sp.array, &[elem]);
        let head = self.b.value(append, &[head, one]);
        let a = self.expr(inner, Ty::ANY.array_of());
        let k = self.expr(j, Ty::NUMBER);
        let n1 = self.b.num(1.0);
        let next = self.b.value(sp.add, &[k, n1]);
        let all = self.b.num(999_999_999_999.0);
        let tail = self.b.value(slice, &[a, next, all]);
        let whole = self.b.value(append, &[head, tail]);
        self.write(inner, None, whole, span, out);
    }

    fn assign(
        &mut self,
        target: &ast::Expr,
        op: &str,
        value: &ast::Expr,
        span: Span,
        out: &mut Vec<Stmt>,
    ) {
        let v = self.expr(value, Ty::ANY);
        let op = match op {
            "" => None,
            "+" => Some("Add"),
            "-" => Some("Subtract"),
            "*" => Some("Multiply"),
            "/" => Some("Divide"),
            "%" => Some("Modulo"),
            "**" => Some("RaiseToPower"),
            "min" => Some("Min"),
            "max" => Some("Max"),
            _ => {
                self.err("E0929", format!("`{op}=` is not supported"), span);
                return;
            }
        };
        if op.is_none()
            && let Some((op, y)) = self.as_modify(target, v)
        {
            return self.write(target, Some(op), y, span, out);
        }
        self.write(target, op, v, span, out);
    }

    /// `x = x op y` as OverPy writes it, one Modify (observed): for
    /// `+ - * / % **`, `min` and `max` with `x` first, the same variable,
    /// player and index on both sides, and no random value among them (the
    /// Set would pick it twice, the Modify once).
    fn as_modify(&mut self, target: &ast::Expr, v: ExprId) -> Option<(&'static str, ExprId)> {
        let Expr::Value(f, args) = self.b.get(v).clone() else {
            return None;
        };
        let sp = self.sp;
        let op = [
            (sp.add, "Add"),
            (sp.subtract, "Subtract"),
            (sp.multiply, "Multiply"),
            (sp.divide, "Divide"),
            (sp.modulo, "Modulo"),
            (sp.raise_to_power, "RaiseToPower"),
            (sp.min, "Min"),
            (sp.max, "Max"),
            (sp.append_to_array, "AppendToArray"),
        ]
        .into_iter()
        .find(|&(g, _)| g == f)?
        .1;
        if args.len() != 2 {
            return None;
        }
        let cur = self.read(target);
        (args[0] == cur && !crate::opt::nondeterministic(&self.b, cur)).then_some((op, args[1]))
    }

    fn del(&mut self, target: &ast::Expr, out: &mut Vec<Stmt>) {
        let E::Index(base, i) = &target.k else {
            self.err("E0930", "`del` takes `array[index]`", target.span);
            return;
        };
        let i = self.expr(i, Ty::NUMBER);
        self.write(base, Some("RemoveFromArrayByIndex"), i, target.span, out);
    }
}

fn first_free(used: &[bool; VARS], _map: &FxHashMap<Box<str>, VarIdx>) -> Option<usize> {
    (0..VARS).find(|&i| !used[i])
}

/// A bare word of an annotation (`eachPlayer`, `ana`).
fn word(e: &ast::Expr) -> Option<&str> {
    match &e.k {
        E::Name(n) => Some(n),
        _ => None,
    }
}

/// `ana`, `wreckingBall`, `dva`, `soldier` → the hero's Workshop name.
fn hero_by_word(w: &str) -> Option<&'static str> {
    let n = names();
    let c = catalog();
    let he = c.enum_by_name("Hero")?;
    let key: String = w
        .chars()
        .filter(|c| *c != '_')
        .collect::<String>()
        .to_lowercase();
    n.by_enum
        .iter()
        .filter(|((e, _), _)| *e == he)
        .find(|((_, cn), _)| cn.replace('_', "").to_lowercase() == key)
        .map(|(_, &v)| c.enum_(he).variants[v as usize].wname)
}

/// The rule names and hidden state the lowering keeps, for tests.
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unoptimized_tests;
#[cfg(test)]
mod width_tests;

pub(crate) fn is_literal(ty: Ty) -> Option<EnumId> {
    match ty.base {
        BaseTy::Literal(e) if ty.depth == 0 => Some(e),
        _ => None,
    }
}

/// Whether `e` is the bare name `n`.
fn is_name(e: &ast::Expr, n: &str) -> bool {
    matches!(&e.k, E::Name(x) if &**x == n)
}
