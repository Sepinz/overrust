//! Which cases of a `match` its arms leave out (Phase II B3): a `match`
//! used as a value needs no `_` arm when its patterns name every variant
//! of a user enum, or both `true` and `false`.

use super::Lowerer;
use crate::types::{Base, Type};
use overrust_workshop::{Expr, ExprId};

impl Lowerer<'_> {
    /// Whether every pattern is a literal case (a number, `true` or
    /// `false`): only then does leaving a case out say anything. A
    /// variable as a pattern may equal any case.
    pub(crate) fn literal_patterns(&self, pats: &[ExprId]) -> bool {
        let sp = self.sp;
        pats.iter().all(|&p| match self.b.get(p) {
            Expr::Num(_) => true,
            Expr::Value(v, a) => a.is_empty() && (*v == sp.r#true || *v == sp.r#false),
            _ => false,
        })
    }

    /// The cases of `t` no pattern in `pats` names, written as the source
    /// would (`Phase::Ended`, `false`). `None` when `t` has no finite set
    /// of cases (numbers, strings, catalog enums, arrays).
    pub(crate) fn missing_cases(&self, t: Type, pats: &[ExprId]) -> Option<Vec<String>> {
        if t.depth != 0 {
            return None;
        }
        match t.base {
            Base::Enum(i) => {
                let ue = &self.enums[i as usize];
                let en = self.name(ue.name).to_string();
                let named: Vec<f64> = pats
                    .iter()
                    .filter_map(|&p| match self.b.get(p) {
                        Expr::Num(n) => Some(*n),
                        _ => None,
                    })
                    .collect();
                Some(
                    ue.variants
                        .iter()
                        .filter(|(_, v)| !named.contains(v))
                        .map(|(s, _)| format!("{en}::{}", self.name(*s)))
                        .collect(),
                )
            }
            Base::Bool => {
                let sp = self.sp;
                let has = |want| {
                    pats.iter()
                        .any(|&p| matches!(self.b.get(p), Expr::Value(v, _) if *v == want))
                };
                let mut out = Vec::new();
                if !has(sp.r#true) {
                    out.push("true".to_string());
                }
                if !has(sp.r#false) {
                    out.push("false".to_string());
                }
                Some(out)
            }
            _ => None,
        }
    }
}
