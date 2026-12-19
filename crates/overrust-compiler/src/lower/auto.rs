//! Which functions may be made subroutines of their own (F2, `--goal size`;
//! `crate::autosub` decides which are), and the subroutines they are made.

use super::{AutoFn, Lowerer, MAX_NAME_LEN, Receiver, SUB_OWNER_BASE};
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

    /// Gives each subroutine made of a function a name no other subroutine
    /// has (`name_2`, `name_3`, ...), within the Workshop's length.
    pub(crate) fn name_auto_subs(&mut self) {
        let made: Vec<SubIdx> = self.auto_fns.iter().filter_map(|x| x.1).collect();
        for s in made {
            let i = usize::from(s.0);
            let Some(base) = self.subroutine_names[i].clone() else {
                continue;
            };
            let taken = |names: &[Option<String>], n: &str| {
                names
                    .iter()
                    .enumerate()
                    .any(|(j, x)| j != i && x.as_deref() == Some(n))
            };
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
}
