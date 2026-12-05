//! The OverRust static type system.
//!
//! Types are small `Copy` values: a base plus an array depth. User enums are
//! numbers at runtime but distinct types at compile time. `Error` is a poison
//! type that is compatible with everything, so one mistake yields one
//! diagnostic instead of a cascade.

use overrust_catalog::{BaseTy, Catalog, Ty};
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Base {
    Error,
    Void,
    Any,
    Number,
    Bool,
    String,
    Vector,
    Player,
    /// Player or array of players (catalog parameter type only).
    Players,
    Team,
    Hero,
    Button,
    Color,
    Map,
    GameMode,
    /// Entity / text / modification handles.
    Handle(BaseTy),
    /// A user-defined enum (index into the compiler's enum table).
    Enum(u16),
    /// A bare catalog enum literal (only valid as an argument).
    Literal(u16),
    /// A user-defined struct (index into the compiler's struct table). It
    /// has no single runtime value: the compiler keeps one per leaf field.
    Struct(u16),
    /// `Option<T>`: a `T`, or Null for `None`. Its own base, so that no
    /// check for a `T` takes it for one.
    Option(Opt),
}

/// What an `Option` may hold: types none of whose values is Null in the
/// game, so that `None` (Null) is never a value. `Any` is the type of a
/// bare `None`, which fits every option.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Opt {
    Any,
    Player,
}

impl Opt {
    /// The option of a scalar `t`, if it may be one.
    pub fn of(t: Type) -> Option<Opt> {
        match (t.base, t.depth) {
            (Base::Player, 0) => Some(Opt::Player),
            _ => None,
        }
    }
    /// The type an option holds.
    pub fn inner(self) -> Type {
        match self {
            Opt::Any => Type::ANY,
            Opt::Player => Type::PLAYER,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Type {
    pub base: Base,
    pub depth: u8,
}

impl Type {
    pub const ERROR: Type = Type::of(Base::Error);
    pub const VOID: Type = Type::of(Base::Void);
    pub const ANY: Type = Type::of(Base::Any);
    pub const NUMBER: Type = Type::of(Base::Number);
    pub const BOOL: Type = Type::of(Base::Bool);
    pub const STRING: Type = Type::of(Base::String);
    pub const VECTOR: Type = Type::of(Base::Vector);
    pub const PLAYER: Type = Type::of(Base::Player);

    pub const fn of(base: Base) -> Type {
        Type { base, depth: 0 }
    }
    pub fn array(self) -> Type {
        Type {
            base: self.base,
            depth: self.depth.saturating_add(1),
        }
    }
    pub fn elem(self) -> Type {
        if self.depth > 0 {
            Type {
                base: self.base,
                depth: self.depth - 1,
            }
        } else {
            match self.base {
                Base::Error => Type::ERROR,
                Base::Players => Type::PLAYER,
                _ => Type::ANY,
            }
        }
    }
    pub fn is_error(self) -> bool {
        self.base == Base::Error
    }
    /// An `Option<T>` (not an array of them): what it holds.
    pub fn option(self) -> Option<Opt> {
        match (self.base, self.depth) {
            (Base::Option(o), 0) => Some(o),
            _ => None,
        }
    }
    pub fn is_any(self) -> bool {
        self.depth == 0 && matches!(self.base, Base::Any | Base::Error)
    }
    pub fn is_array_like(self) -> bool {
        self.depth > 0 || matches!(self.base, Base::Any | Base::Error | Base::Players)
    }
    /// A struct, or an array of structs.
    pub fn is_struct(self) -> bool {
        matches!(self.base, Base::Struct(_))
    }
    pub fn is_numeric(self) -> bool {
        self.depth == 0 && matches!(self.base, Base::Number | Base::Any | Base::Error)
    }

    pub fn from_catalog(t: Ty) -> Type {
        let base = match t.base {
            BaseTy::Void => Base::Void,
            BaseTy::Any => Base::Any,
            BaseTy::Number => Base::Number,
            BaseTy::Bool => Base::Bool,
            BaseTy::String => Base::String,
            BaseTy::Vector => Base::Vector,
            BaseTy::Player => Base::Player,
            BaseTy::Players => Base::Players,
            BaseTy::Team => Base::Team,
            BaseTy::Hero => Base::Hero,
            BaseTy::Button => Base::Button,
            BaseTy::Color => Base::Color,
            BaseTy::Map => Base::Map,
            BaseTy::GameMode => Base::GameMode,
            BaseTy::Literal(e) => Base::Literal(e.0),
            BaseTy::Var => Base::Any,
            h => Base::Handle(h),
        };
        Type {
            base,
            depth: t.depth,
        }
    }

    /// Whether a value of type `actual` may be passed where `self` is expected.
    pub fn accepts(self, actual: Type) -> bool {
        if self == actual || self.is_error() || actual.is_error() {
            return true;
        }
        // A struct is no single value: `Any` neither holds one nor
        // stands for one.
        if self.is_struct() || actual.is_struct() {
            return self.depth > 0 && actual.depth == self.depth && actual.base == Base::Any;
        }
        if self.is_any() || actual.is_any() {
            return true;
        }
        // `None` fits every option; otherwise an option holds one type.
        if let (Base::Option(a), Base::Option(b)) = (self.base, actual.base) {
            return self.depth == actual.depth && (a == b || b == Opt::Any || a == Opt::Any);
        }
        if actual.is_error() || self.is_error() {
            return true;
        }
        // `Players` accepts a player or any array of players (or arrays of Any).
        if self.depth == 0 && self.base == Base::Players {
            return (actual.base == Base::Player && actual.depth <= 1)
                || (actual.depth == 1 && actual.base == Base::Any)
                || actual.base == Base::Players;
        }
        if actual.depth == 0 && actual.base == Base::Players {
            return self.base == Base::Player && self.depth <= 1;
        }
        // Arrays: element-wise; `[Any]` (e.g. empty arrays) fits any array.
        if self.depth > 0 && actual.depth > 0 {
            return self.elem().accepts(actual.elem());
        }
        // An array of Any can also stand in for a scalar Any-ish slot handled above.
        false
    }

    pub fn display<'a>(
        self,
        names: &'a dyn Fn(u16) -> String,
        cat: &'a Catalog,
    ) -> TypeDisplay<'a> {
        TypeDisplay {
            ty: self,
            names,
            cat,
        }
    }
}

/// Set in the index passed to a type display's name function for a
/// struct (the index without it is an enum's).
pub const STRUCT_NAME: u16 = 0x8000;

pub struct TypeDisplay<'a> {
    ty: Type,
    names: &'a dyn Fn(u16) -> String,
    cat: &'a Catalog,
}

impl fmt::Display for TypeDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for _ in 0..self.ty.depth {
            f.write_str("[")?;
        }
        match self.ty.base {
            Base::Error => f.write_str("{error}")?,
            Base::Void => f.write_str("()")?,
            Base::Any => f.write_str("Any")?,
            Base::Number => f.write_str("Number")?,
            Base::Bool => f.write_str("Bool")?,
            Base::String => f.write_str("String")?,
            Base::Vector => f.write_str("Vector")?,
            Base::Player => f.write_str("Player")?,
            Base::Players => f.write_str("Player or [Player]")?,
            Base::Team => f.write_str("Team")?,
            Base::Hero => f.write_str("Hero")?,
            Base::Button => f.write_str("Button")?,
            Base::Color => f.write_str("Color")?,
            Base::Map => f.write_str("Map")?,
            Base::GameMode => f.write_str("GameMode")?,
            Base::Handle(h) => write!(f, "{}", Ty::of(h))?,
            Base::Enum(i) => f.write_str(&(self.names)(i))?,
            Base::Struct(i) => f.write_str(&(self.names)(i | STRUCT_NAME))?,
            Base::Literal(e) => f.write_str(self.cat.enums[e as usize].name)?,
            Base::Option(o) => {
                f.write_str("Option<")?;
                fmt::Display::fmt(&o.inner().display(self.names, self.cat), f)?;
                f.write_str(">")?;
            }
        }
        for _ in 0..self.ty.depth {
            f.write_str("]")?;
        }
        Ok(())
    }
}

/// Resolves a type name written in source.
pub fn builtin_type(name: &str) -> Option<Type> {
    Some(Type::of(match name {
        "Any" => Base::Any,
        "Number" | "Num" => Base::Number,
        "Bool" => Base::Bool,
        "String" | "Str" => Base::String,
        "Vector" | "Vec3" => Base::Vector,
        "Player" => Base::Player,
        "Team" => Base::Team,
        "Hero" => Base::Hero,
        "Button" => Base::Button,
        "Color" => Base::Color,
        "Map" => Base::Map,
        "GameMode" => Base::GameMode,
        "EntityId" => Base::Handle(BaseTy::EntityId),
        "TextId" => Base::Handle(BaseTy::TextId),
        "DamageModId" => Base::Handle(BaseTy::DamageModId),
        "HealModId" => Base::Handle(BaseTy::HealModId),
        "DamageOverTimeId" | "DotId" => Base::Handle(BaseTy::DamageOverTimeId),
        "HealOverTimeId" | "HotId" => Base::Handle(BaseTy::HealOverTimeId),
        "HealthPoolId" => Base::Handle(BaseTy::HealthPoolId),
        _ => return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assignability() {
        let players = Type::of(Base::Players);
        assert!(players.accepts(Type::PLAYER));
        assert!(players.accepts(Type::PLAYER.array()));
        assert!(!players.accepts(Type::NUMBER));
        assert!(Type::NUMBER.array().accepts(Type::ANY.array()));
        assert!(!Type::NUMBER.accepts(Type::STRING));
        assert!(Type::NUMBER.accepts(Type::ERROR));
        assert!(Type::ANY.accepts(Type::VECTOR.array()));
        assert!(!Type::NUMBER.array().accepts(Type::NUMBER));
    }

    #[test]
    fn structs_are_not_any() {
        let s = Type::of(Base::Struct(0));
        assert!(s.accepts(s));
        assert!(!Type::ANY.accepts(s));
        assert!(!s.accepts(Type::ANY));
        assert!(!s.accepts(Type::of(Base::Struct(1))));
        assert!(s.accepts(Type::ERROR));
        // `[]` is an empty array of any struct.
        assert!(s.array().accepts(Type::ANY.array()));
        assert!(!s.array().accepts(s));
    }

    #[test]
    fn an_option_is_not_what_it_holds() {
        let o = Type::of(Base::Option(Opt::Player));
        let none = Type::of(Base::Option(Opt::Any));
        assert!(o.accepts(o));
        assert!(o.accepts(none));
        assert!(!Type::PLAYER.accepts(o));
        assert!(!o.accepts(Type::PLAYER));
        assert!(!Type::of(Base::Players).accepts(o));
        assert!(!Type::NUMBER.accepts(o));
        // `Any` is untyped: it takes and stands for anything.
        assert!(Type::ANY.accepts(o));
        assert!(o.accepts(Type::ANY));
        assert!(o.array().accepts(none.array()));
        assert!(!o.array().accepts(Type::PLAYER.array()));
    }
}
