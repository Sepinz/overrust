//! OverPy's spelling of catalog elements: `catalog/overpy.tsv` (observed
//! from OverPy by `bench/overpy_names.py`) plus the aliases below, each
//! observed with `bench/opy_eval.js`.

use overrust_catalog::{ActionId, EnumId, EventId, ValueId, catalog};
use overrust_syntax::FxHashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("../../../../catalog/overpy.tsv");

/// Older or shorter spellings OverPy also accepts, and spellings the table
/// misses (a default its decompiler never writes), in the table's format.
/// Each was observed: `node bench/opy_eval.js '<call>'` shows the
/// Workshop element it writes.
const ALIASES: &str = "\
fn\tvalue\tall_players\tgetAllPlayers\t-\t-\t0\t0=All Teams
fn\tvalue\tcurrent_map\tgetCurrentMap\t-\t-\t0
fn\tvalue\tupdate_every_frame\tupdateEveryTick\t-\t0\t1
fn\taction\tlog_to_inspector\tprintLog\t-\t0\t1
fn\tvalue\tinput_binding_string\tbuttonString\t-\t0\t1
fn\tvalue\tdirection_from_angles\tangleToDirection\t-\t0,1\t2
fn\tvalue\thero_of\tgetCurrentHero\t0\t-\t0
fn\tvalue\thas_status\thasStatusEffect\t0\t1\t1
fn\taction\tstart_rule\tstartRule\t-\t0\t1\t1=Restart Rule
fn\taction\tstart_heal_over_time\tstartHoT\t0\t1,2,3\t3
fn\taction\tstop_heal_over_time\tstopHoT\t-\t0\t1
fn\taction\tstop_all_heal_over_time\tstopAllHoT\t0\t-\t0
fn\tvalue\tlast_heal_over_time_id\tgetLastHoT\t-\t-\t0
fn\taction\tstart_damage_over_time\tstartDoT\t0\t1,2,3\t3
fn\taction\tstop_damage_over_time\tstopDoT\t-\t0\t1
fn\taction\tstop_all_damage_over_time\tstopAllDoT\t0\t-\t0
fn\tvalue\tlast_damage_over_time_id\tgetLastDoT\t-\t-\t0
fn\taction\tdisable_hero_hud\tdisableHeroHUD\t0\t-\t0
fn\taction\tmove_player_to_team\tmoveToTeam\t-\t0,1,2\t1
const\tHudReevaluation\tVisibleToSortOrderStringAndColor\tHudReeval.VISIBILITY_SORT_ORDER_STRING_AND_COLOR
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elem {
    Action(ActionId),
    Value(ValueId),
}

/// Where an OverPy argument goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    /// The k-th positional argument is catalog parameter `.0`.
    Pos(u8),
    /// The keyword argument `name=` is catalog parameter `.1`.
    Kw(&'static str, u8),
}

#[derive(Clone, Debug)]
pub struct FnName {
    pub elem: Elem,
    /// The catalog parameter written before the dot (`p.getHealth()`).
    pub recv: Option<u8>,
    /// Arguments in OverPy's order.
    pub order: Vec<Slot>,
    /// Written without parentheses (`eventPlayer`, `Vector.UP`).
    pub bare: bool,
    /// Defaults OverPy fills in for omitted parameters (Workshop text).
    pub defaults: Vec<(u8, &'static str)>,
    /// How many arguments (after the receiver) OverPy requires, if known.
    pub required: Option<usize>,
}

#[derive(Default)]
pub struct Names {
    /// Free functions and names, by OverPy name (`hudText`, `eventPlayer`,
    /// `random.randint`). A name may be both an action and a value.
    pub free: FxHashMap<&'static str, Vec<FnName>>,
    /// Member functions (`p.getHealth()`), by name.
    pub member: FxHashMap<&'static str, Vec<FnName>>,
    /// `Hero.ANA` → (enum, variant): every catalog enum with that spelling.
    pub consts: FxHashMap<(&'static str, &'static str), Vec<(EnumId, u16)>>,
    /// The constant part (`ANA`) of every spelling, per catalog enum: an
    /// argument of a known enum resolves by it alone (OverPy accepts
    /// `ChaseReeval.NONE` where either chase enum is expected).
    pub by_enum: FxHashMap<(EnumId, &'static str), u16>,
    /// The OverPy enum prefixes (`Hero`, `DynamicEffect`, ...).
    pub enum_names: FxHashMap<&'static str, Vec<EnumId>>,
    pub events: FxHashMap<&'static str, EventId>,
    /// The OverPy enum name of each catalog enum, for messages.
    pub opy_enum: FxHashMap<EnumId, &'static str>,
}

pub fn names() -> &'static Names {
    static N: OnceLock<Names> = OnceLock::new();
    N.get_or_init(load)
}

fn parse_fn(cols: &[&'static str]) -> Option<(&'static str, FnName)> {
    let c = catalog();
    let elem = match cols[1] {
        "action" => Elem::Action(c.action_by_ident(cols[2])?),
        _ => Elem::Value(c.value_by_ident(cols[2])?),
    };
    let recv = cols[4].parse().ok();
    let bare = cols[5] == "=";
    let order = if bare || cols[5] == "-" {
        Vec::new()
    } else {
        cols[5]
            .split(',')
            .filter_map(|s| match s.split_once('=') {
                Some((k, v)) => Some(Slot::Kw(k, v.parse().ok()?)),
                None => Some(Slot::Pos(s.parse().ok()?)),
            })
            .collect()
    };
    let defaults = cols
        .get(7..)
        .unwrap_or(&[])
        .iter()
        .filter_map(|d| {
            let (k, v) = d.split_once('=')?;
            Some((k.parse().ok()?, v))
        })
        .collect();
    Some((
        cols[3],
        FnName {
            elem,
            recv,
            order,
            bare,
            defaults,
            required: cols.get(6).and_then(|r| r.parse().ok()),
        },
    ))
}

fn load() -> Names {
    let c = catalog();
    let mut n = Names::default();
    for line in TABLE.lines().chain(ALIASES.lines()) {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let cols: Vec<&'static str> = line.split('\t').collect();
        match cols[0] {
            "fn" if cols.len() >= 7 => {
                let Some((name, f)) = parse_fn(&cols) else {
                    continue;
                };
                let table = if f.recv.is_some() {
                    &mut n.member
                } else {
                    &mut n.free
                };
                // An alias row for the same element replaces the observed
                // one (it adds defaults OverPy's decompiler never shows).
                let fs = table.entry(name).or_default();
                match fs.iter_mut().find(|g| g.elem == f.elem) {
                    Some(g) => *g = f,
                    None => fs.push(f),
                }
            }
            "const" if cols.len() >= 4 => {
                let Some(e) = c.enum_by_name(cols[1]) else {
                    continue;
                };
                let Some(v) = c.enum_(e).variant(cols[2]) else {
                    continue;
                };
                let Some((en, cn)) = cols[3].split_once('.') else {
                    continue;
                };
                n.consts.entry((en, cn)).or_default().push((e, v));
                n.by_enum.entry((e, cn)).or_insert(v);
                let ids = n.enum_names.entry(en).or_default();
                if !ids.contains(&e) {
                    ids.push(e);
                }
                n.opy_enum.entry(e).or_insert(en);
            }
            "event" if cols.len() >= 3 => {
                if let Some(id) = c.event_by_ident(cols[1]) {
                    n.events.insert(cols[2], id);
                }
            }
            _ => {}
        }
    }
    // Teams are written `Team.ALL`, `Team.1`, `Team.2` (the decompiler
    // writes them as syntax, so the table has no rows for them).
    if let Some(te) = c.enum_by_name("Team") {
        for (cn, ident) in [("ALL", "AllTeams"), ("1", "Team1"), ("2", "Team2")] {
            if let Some(v) = c.enum_(te).variant(ident) {
                n.consts.entry(("Team", cn)).or_default().push((te, v));
                n.by_enum.insert((te, cn), v);
            }
        }
        n.enum_names.entry("Team").or_default().push(te);
        n.opy_enum.insert(te, "Team");
    }
    n
}

impl Names {
    /// The variant of enum `e` spelled `CONST` (any OverPy enum prefix).
    pub fn variant(&self, e: EnumId, cn: &str) -> Option<u16> {
        self.by_enum.get(&(e, cn)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_loads_and_resolves_common_names() {
        let n = names();
        assert!(n.free.len() > 200, "{}", n.free.len());
        assert!(n.free.contains_key("hudText"));
        assert!(n.free.contains_key("eventPlayer"));
        assert!(n.member.contains_key("getHealth"));
        assert!(n.events.contains_key("eachPlayer"));
        assert!(!n.consts[&("Hero", "ANA")].is_empty());
        assert!(!n.consts[&("Team", "1")].is_empty());
        let wait = &n.free["wait"][0];
        assert_eq!(wait.defaults.len(), 2);
    }

    /// Every OverPy name resolves to a catalog element: a catalog rename
    /// must be mirrored in `overpy.tsv` (rerun `bench/overpy_names.py`).
    #[test]
    fn every_row_resolves() {
        let c = catalog();
        for line in TABLE.lines().chain(ALIASES.lines()) {
            let cols: Vec<&'static str> = line.split('\t').collect();
            match cols[0] {
                "fn" => assert!(parse_fn(&cols).is_some(), "{line}"),
                "const" => {
                    let e = c.enum_by_name(cols[1]).unwrap_or_else(|| panic!("{line}"));
                    assert!(c.enum_(e).variant(cols[2]).is_some(), "{line}");
                }
                "event" => assert!(c.event_by_ident(cols[1]).is_some(), "{line}"),
                _ => {}
            }
        }
    }
}
