//! Which functions may be made subroutines of their own (F2, `--goal size`;
//! `crate::autosub` decides which are), and the subroutines they are made.

use super::{Lowerer, MAX_NAME_LEN, Receiver, SUB_OWNER_BASE};
use overrust_syntax::ast::{FnDecl, Item, ItemKind};
use overrust_workshop::SubIdx;

impl Lowerer<'_> {
    /// For the function about to be added (index `self.fns.len()`), not
    /// declared `#[subroutine]`: the subroutine it is made, named `name`,
    /// when it may be one and [`super::With::auto_subs`] has it. A method
    /// gives its struct `st`.
    pub(crate) fn auto_sub(
        &mut self,
        item: &Item,
        f: &FnDecl,
        st: Option<u16>,
        name: String,
    ) -> Option<SubIdx> {
        let fi = self.fns.len();
        if !self.may_be_auto(item, f, st) {
            return None;
        }
        let sub = (self.auto_subs.has(fi) && self.subroutine_names.len() < self.room).then(|| {
            self.subroutine_names.push(Some(name));
            SubIdx(self.subroutine_names.len() as u8 - 1)
        });
        self.auto_fns.push((fi, sub));
        sub
    }

    /// Statement-bodied: no return value, or a body that is not one
    /// expression (which is inlined as one, and stays live in an argument
    /// the game keeps evaluating). Not generic (nor a method of a generic
    /// struct), no closure parameter, no `&mut self`, no default argument,
    /// a body, and no attribute but `#[allow]`.
    fn may_be_auto(&self, item: &Item, f: &FnDecl, st: Option<u16>) -> bool {
        f.generics.is_empty()
            && (f.ret.is_none() || !super::live::expressible(&f.body))
            && !f.required
            && !f.body.stmts.is_empty()
            && item.attrs.iter().all(|a| self.name(a.name.sym) == "allow")
            && f.params.iter().all(|p| {
                p.default.is_none()
                    && p.receiver != Some(Receiver::RefMut)
                    && !p.ty.as_ref().is_some_and(super::closure::is_fn_type)
            })
            && st.is_none_or(|s| self.structs[usize::from(s)].generics.is_empty())
    }

    /// Gives each subroutine declared `#[subroutine]` whose name the
    /// compiler made (a method's `Struct_method`, a package's function's
    /// `package_function`) a name no subroutine declared before it, nor
    /// one the source names, has: numbered (`S_m_2`, `S_m_3`, ...) in the
    /// order they are declared. A name the source writes (a `#[subroutine]`
    /// function of the program's own) is kept; two of those cannot meet,
    /// as two functions of one name are refused (E0303). The subroutines
    /// made of functions are named after ([`Self::name_auto_subs`]).
    pub(crate) fn unique_declared_subs(&mut self) {
        let auto: Vec<usize> = (self.auto_fns.iter())
            .filter_map(|x| x.1.map(|s| usize::from(s.0)))
            .collect();
        let mut kept: Vec<String> = (self.written_subs.iter())
            .filter_map(|&i| self.subroutine_names[i].clone())
            .collect();
        for i in 0..self.subroutine_names.len() {
            if auto.contains(&i) || self.written_subs.contains(&i) {
                continue;
            }
            let Some(base) = self.subroutine_names[i].clone() else {
                continue;
            };
            let mut name = base.clone();
            let mut k = 2;
            while kept.contains(&name) {
                let tail = format!("_{k}");
                let mut s = base.clone();
                crate::names::cut(&mut s, MAX_NAME_LEN - tail.len());
                name = s + &tail;
                k += 1;
            }
            kept.push(name.clone());
            self.subroutine_names[i] = Some(name);
        }
    }

    /// Gives each subroutine made of a function a Workshop name no other
    /// subroutine has: the function's with only ASCII letters, digits and
    /// `_` (`café` gives `caf`), numbered where it is taken (`name_2`,
    /// `name_3`, ...), within the Workshop's length. The copies of it
    /// (`Lowerer::own_copy`) are named after it, so after this.
    pub(crate) fn name_auto_subs(&mut self) {
        let made: Vec<SubIdx> = self.auto_fns.iter().filter_map(|x| x.1).collect();
        for s in made {
            let i = usize::from(s.0);
            let Some(base) = self.subroutine_names[i]
                .as_deref()
                .map(crate::names::ascii_name)
            else {
                continue;
            };
            let taken = |names: &[Option<String>], n: &str| {
                names
                    .iter()
                    .enumerate()
                    .any(|(j, x)| j != i && x.as_deref() == Some(n))
            };
            // ASCII: a character is a byte.
            let mut name: String = base.chars().take(MAX_NAME_LEN).collect();
            let mut k = 2;
            while taken(&self.subroutine_names, &name) {
                let tail = format!("_{k}");
                let keep = MAX_NAME_LEN.saturating_sub(tail.len());
                name = base.chars().take(keep).collect::<String>() + &tail;
                k += 1;
            }
            self.subroutine_names[i] = Some(name);
        }
    }

    /// The functions that may be made subroutines, how often each was
    /// called, and whether a local of its body is read by an argument the
    /// game keeps evaluating.
    pub(crate) fn auto_table(&self) -> Vec<AutoFn> {
        (self.auto_fns.iter())
            .map(|&(fi, sub)| {
                // The function and its copies, by their index.
                let own: Vec<usize> = std::iter::once(fi)
                    .chain((0..self.fns.len()).filter(|&c| self.fns[c].copy_of == Some(fi)))
                    .collect();
                AutoFn {
                    fi,
                    calls: self.fn_calls.get(fi).copied().unwrap_or(0),
                    sub,
                    copies: own[1..].iter().filter_map(|&c| self.fns[c].sub).collect(),
                    live: sub.is_some()
                        && self.locals.iter().any(|l| {
                            (l.reeval || l.pinned)
                                && own.iter().any(|&c| l.owner == SUB_OWNER_BASE + c as u32)
                        }),
                    raw: self.raw_control.get(fi).copied().unwrap_or(0) != 0,
                    hot: self.hot_calls.get(fi).copied().unwrap_or(false),
                    span: {
                        let sp = self.fn_item(fi).span;
                        (sp.lo, sp.hi)
                    },
                    params: match &self.fn_item(fi).kind {
                        ItemKind::Fn(f) => f.params.len() as u32,
                        _ => 0,
                    },
                }
            })
            .collect()
    }

    /// Counts a call of function `fi` (inlined or a subroutine's call
    /// site), for the accounting.
    pub(crate) fn note_call(&mut self, fi: usize) {
        if self.account {
            if self.fn_calls.len() <= fi {
                self.fn_calls.resize(self.fns.len().max(fi + 1), 0);
            }
            self.fn_calls[fi] += 1;
            if self.loop_depth + self.outer_loops > 0 {
                if self.hot_calls.len() <= fi {
                    self.hot_calls.resize(fi + 1, false);
                }
                self.hot_calls[fi] = true;
            }
        }
    }

    /// Marks function `fi` with `bits` of [`Lowerer::raw_control`].
    fn mark_raw_control(&mut self, fi: usize, bits: u8) {
        if self.raw_control.len() <= fi {
            self.raw_control.resize(fi + 1, 0);
        }
        self.raw_control[fi] |= bits;
    }

    /// A control action `a` written in the source: marks the function
    /// whose body is being inlined when `a`'s scope is that body
    /// (`crate::control`): it ends, restarts or jumps within it, tests the
    /// rule's conditions, or is a `Break` or `Continue` outside its loops.
    /// (Its `return`s are the compiler's: they never come here.)
    pub(crate) fn note_control(&mut self, a: overrust_catalog::ActionId) {
        use crate::control::{Control, Scope};
        let bits = match Control::get().scope(a) {
            Scope::Returns | Scope::Restarts | Scope::Counts | Scope::RuleConditions => RAW_LEAVES,
            Scope::LoopJump if self.loop_depth == 0 => RAW_JUMPS,
            Scope::LoopJump | Scope::Waits | Scope::Free => 0,
        };
        if bits != 0
            && let Some(&fi) = self.inline_stack.last()
        {
            self.mark_raw_control(fi, bits);
        }
    }

    /// After inlining `fi` into the body on top of the inline stack: that
    /// body runs `fi`'s control actions too, but for a `break` or
    /// `continue` that one of its own loops takes.
    pub(crate) fn pass_control(&mut self, fi: usize) {
        let bits = self.raw_control.get(fi).copied().unwrap_or(0);
        let Some(&caller) = self.inline_stack.last() else {
            return;
        };
        let keep = if self.loop_depth == 0 {
            bits
        } else {
            bits & RAW_LEAVES
        };
        if keep != 0 {
            self.mark_raw_control(caller, keep);
        }
    }
}

/// Functions that are lowered as subroutines of their own, though not
/// declared `#[subroutine]` (F2, `--goal size`, see `autosub.rs`): by
/// their index among the program's functions, which is the same in every
/// lowering of one program.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct AutoSubs {
    bits: [u64; 16],
}

impl AutoSubs {
    /// Functions past this index are never made subroutines.
    pub const MAX: usize = 1024;

    pub fn has(&self, fi: usize) -> bool {
        fi < Self::MAX && self.bits[fi / 64] & (1 << (fi % 64)) != 0
    }

    pub fn with(mut self, fi: usize) -> Self {
        if fi < Self::MAX {
            self.bits[fi / 64] |= 1 << (fi % 64);
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.bits.iter().all(|&b| b == 0)
    }
}

/// [`Lowerer::raw_control`]: an action that leaves the body (`Abort`,
/// `Loop`, `Skip`, their `If` forms).
const RAW_LEAVES: u8 = 1;
/// [`Lowerer::raw_control`]: a `Break` or `Continue` outside the body's own
/// loops.
const RAW_JUMPS: u8 = 2;

/// A function that may be made a subroutine of its own (F2): one that is
/// not declared one, takes no closure, no `&mut self` and no default
/// argument, is not generic, has a body, and returns nothing or has a
/// body that cannot be written as one expression (`Lowerer::may_be_auto`).
#[derive(Clone, Debug)]
pub struct AutoFn {
    /// Its index among the program's functions.
    pub fi: usize,
    /// Calls lowered (with [`With::account`]): inlined copies, or the call
    /// sites of the subroutine it was made.
    pub calls: u32,
    /// The subroutine it was made, if it is in [`With::auto_subs`].
    pub sub: Option<SubIdx>,
    /// The copies of that subroutine made for calls where there is no
    /// player to keep its locals on (`left` rules, the initial values of
    /// globals, a test: `Lowerer::own_copy`): each is a subroutine of the
    /// function too, with callers of its own.
    pub copies: Vec<SubIdx>,
    /// Its body, or a copy's, has a local (a parameter included) that an
    /// argument the game keeps evaluating reads: as a subroutine, the next
    /// call would change what that argument shows.
    pub live: bool,
    /// Its body runs a control action of its own (see
    /// [`Lowerer::raw_control`]): as a subroutine, it would act on the
    /// subroutine.
    pub raw: bool,
    /// A call of it lies in a loop: as a subroutine, each run of the loop
    /// would add a call and the writing of the arguments.
    pub hot: bool,
    /// Where it is declared (its item, a global offset): the statements
    /// inlined from it have their origin there.
    pub span: (u32, u32),
    /// Its parameters, written at each call of the subroutine.
    pub params: u32,
}
