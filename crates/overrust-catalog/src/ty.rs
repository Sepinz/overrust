//! Workshop-level types used by the catalog.
//!
//! `Ty` is a 4-byte `Copy` value: a base type plus an array depth, which is
//! all the structure Workshop types have.

use crate::EnumId;
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BaseTy {
    Void,
    Any,
    Number,
    Bool,
    String,
    Vector,
    Player,
    /// A player or an array of players.
    Players,
    Team,
    Hero,
    Button,
    Color,
    Map,
    GameMode,
    EntityId,
    TextId,
    DamageModId,
    HealModId,
    HealOverTimeId,
    DamageOverTimeId,
    HealthPoolId,
    /// A bare variable name in Workshop text (`A` in `Set Global Variable(A, 1)`).
    Var,
    /// A bare enum literal (`Ignore Condition`).
    Literal(EnumId),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Ty {
    pub base: BaseTy,
    /// Number of array levels: `Array<Array<Number>>` has depth 2.
    pub depth: u8,
}

impl Ty {
    pub const VOID: Ty = Ty::of(BaseTy::Void);
    pub const ANY: Ty = Ty::of(BaseTy::Any);
    pub const NUMBER: Ty = Ty::of(BaseTy::Number);
    pub const BOOL: Ty = Ty::of(BaseTy::Bool);
    pub const STRING: Ty = Ty::of(BaseTy::String);
    pub const VECTOR: Ty = Ty::of(BaseTy::Vector);
    pub const PLAYER: Ty = Ty::of(BaseTy::Player);
    pub const PLAYERS: Ty = Ty::of(BaseTy::Players);

    pub const fn of(base: BaseTy) -> Ty {
        Ty { base, depth: 0 }
    }
    pub const fn array_of(self) -> Ty {
        Ty {
            base: self.base,
            depth: self.depth + 1,
        }
    }
    pub fn element(self) -> Ty {
        if self.depth == 0 {
            // Indexing Any or Players yields Any/Player respectively.
            match self.base {
                BaseTy::Players => Ty::PLAYER,
                _ => Ty::ANY,
            }
        } else {
            Ty {
                base: self.base,
                depth: self.depth - 1,
            }
        }
    }
    pub fn is_array(self) -> bool {
        self.depth > 0
    }

    /// Parses a catalog type name; `enum_lookup` resolves `@Enum` names.
    pub fn parse(s: &str, enum_lookup: &dyn Fn(&str) -> Option<EnumId>) -> Option<Ty> {
        let s = s.trim();
        if let Some(inner) = s.strip_prefix("Array<").and_then(|r| r.strip_suffix('>')) {
            return Ty::parse(inner, enum_lookup).map(Ty::array_of);
        }
        if let Some(e) = s.strip_prefix('@') {
            return enum_lookup(e).map(|id| Ty::of(BaseTy::Literal(id)));
        }
        let b = match s {
            "Void" => BaseTy::Void,
            "Any" => BaseTy::Any,
            "Number" => BaseTy::Number,
            "Bool" => BaseTy::Bool,
            "String" => BaseTy::String,
            "Vector" => BaseTy::Vector,
            "Player" => BaseTy::Player,
            "Players" => BaseTy::Players,
            "Team" => BaseTy::Team,
            "Hero" => BaseTy::Hero,
            "Button" => BaseTy::Button,
            "Color" => BaseTy::Color,
            "Map" => BaseTy::Map,
            "GameMode" => BaseTy::GameMode,
            "EntityId" => BaseTy::EntityId,
            "TextId" => BaseTy::TextId,
            "DamageModId" => BaseTy::DamageModId,
            "HealModId" => BaseTy::HealModId,
            "HealOverTimeId" => BaseTy::HealOverTimeId,
            "DamageOverTimeId" => BaseTy::DamageOverTimeId,
            "HealthPoolId" => BaseTy::HealthPoolId,
            "Var" => BaseTy::Var,
            _ => return None,
        };
        Some(Ty::of(b))
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for _ in 0..self.depth {
            f.write_str("[")?;
        }
        let name = match self.base {
            BaseTy::Void => "()",
            BaseTy::Any => "Any",
            BaseTy::Number => "Number",
            BaseTy::Bool => "Bool",
            BaseTy::String => "String",
            BaseTy::Vector => "Vector",
            BaseTy::Player => "Player",
            BaseTy::Players => "Players",
            BaseTy::Team => "Team",
            BaseTy::Hero => "Hero",
            BaseTy::Button => "Button",
            BaseTy::Color => "Color",
            BaseTy::Map => "Map",
            BaseTy::GameMode => "GameMode",
            BaseTy::EntityId => "EntityId",
            BaseTy::TextId => "TextId",
            BaseTy::DamageModId => "DamageModId",
            BaseTy::HealModId => "HealModId",
            BaseTy::HealOverTimeId => "HealOverTimeId",
            BaseTy::DamageOverTimeId => "DamageOverTimeId",
            BaseTy::HealthPoolId => "HealthPoolId",
            BaseTy::Var => "variable",
            BaseTy::Literal(_) => "constant",
        };
        f.write_str(name)?;
        for _ in 0..self.depth {
            f.write_str("]")?;
        }
        Ok(())
    }
}
