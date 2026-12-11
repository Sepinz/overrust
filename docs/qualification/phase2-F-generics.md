# Qualification: Phase II F, generics and traits

_2026-12-10, branch `p2/generics`, on phase2/main `d2dd90d`. Package F of
[docs/design/phase2.md](../design/phase2.md)._

## Scope

Generic functions, generic structs, traits with compile-time methods and
bounds, and `impl` on built-in types. Static dispatch only. Not in this
package: associated types, const generics, generic enums, `where`
clauses and trait type parameters (none of these is parsed, so each is a
syntax error), and run-time dispatch (`dyn`), generic closure types,
specialised impls (`impl Pool<Number>`), `impl Trait` in argument
position and generic `#[subroutine]`s (each refused with its own error,
below).

## Syntax

```rust
fn largest<T>(a: T, b: T) -> T { if a > b { a } else { b } }
let n = largest(3, 9);                 // T inferred from the arguments
let m = largest::<Number>(3, 9);       // or written (turbofish)

trait Scored {
    fn score(self) -> Number;                      // required
    fn double(self) -> Number { self.score() * 2 } // default
}
impl Scored for Zone { fn score(self) -> Number { self.radius } }
impl Scored for Number { fn score(self) -> Number { self } }
fn best<T: Scored>(a: T, b: T) -> T { if a.score() > b.score() { a } else { b } }

impl Player { fn is_boss(self) -> Bool { health(self) > 500 } }
impl Vector { fn flat(self) -> Vector { vector(self.x, 0, self.z) } }

struct Pool<T> { items: [T], cap: Number }
impl<T> Pool<T> {
    fn new(cap: Number) -> Self { Pool { items: [], cap } }
    fn full(&self) -> Bool { self.items.len() >= self.cap }
}
global ps: Pool<Player> = Pool::<Player>::new(8);
```

Grammar additions: `fn name<T, U: A + B>(..)`, `struct Name<T> {..}`,
`impl<T> Name<T> {..}`, `impl<T> Trait for Name<T> {..}`, `trait Name {..}`
(the word `trait` is read only at the start of an item, so it stays usable
as a name), types `Name<A, B>`, and `::<A, B>` after a name or path
segment. `Array<T>` and `Option<T>` keep their meaning; any other
`Name<..>` is a generic struct.

## Where monomorphisation happens

At inlining, which the compiler already does for every plain `fn`. A call
of a generic function lowers its arguments (the expected type of one is
known once the parameters it names are bound), infers each type parameter
from the argument types (`Lowerer::infer_from`), and lowers the body with
`Lowerer::tenv` replaced by the bindings: the body then sees `Number`
where it wrote `T`. The environment is replaced, not extended, so a
generic function does not see its caller's parameters. Nothing of the
generic remains at run time and no element is added: a program that uses
no generics lowers exactly as before (every existing golden output is
unchanged).

* A type parameter that no argument gives and no turbofish writes is
  E0540. An argument of type `Any` binds nothing but is not an error: the
  parameter is `Any`.
* A method called on a value of type `T` is looked up on the type `T`
  stands for in that instantiation. Trait bounds are checked at the call
  (E0541), as a template would; a method outside the bounds that the type
  happens to have is not refused.
* A generic struct `Pool<Number>` is a struct of its own, laid out when
  first named (its leaves are those of `Pool` with `T` replaced); the
  instances of one struct share its methods, lowered with `Self` and the
  type parameters bound to that instance.
* `impl Player { .. }` registers the methods under the type `Player`; a
  call `p.is_boss()` finds a user method before the catalog's.

## Errors

| Code | Meaning |
|---|---|
| E0538 | wrong number of type arguments |
| E0539 | a generic struct named with the wrong number of type arguments, or without any |
| E0540 | a type parameter that cannot be inferred |
| E0541 | a trait bound that the type does not satisfy |
| E0542 | unknown trait |
| E0543 | an `impl` of a trait that misses a required method, adds one the trait does not have, or repeats one |
| E0544 | a generic form that is not supported: `#[subroutine]`, a closure type naming a type parameter, a method type parameter that hides the `impl`'s, and similar (a specialised `impl Pool<Number>` is E0539) |
| E0545 | `dyn Trait` |
| E0546 | `impl Trait` as a type |
| E0547 | type arguments written twice in one path |

## What is refused, and why

* `dyn Trait` (E0545): a value is never stored with its type, and the
  design has no run-time dispatch.
* `impl Trait` in argument position (E0546): write the type parameter,
  `fn f<T: Trait>(x: T)`.
* Generic `#[subroutine]` (E0544): a subroutine is one copy of the code;
  a generic function is one copy per type.
* A generic closure type (`fn f<T>(g: fn(T) -> Bool)`, E0544).
* Associated types, const generics, generic enums, `where` clauses: not parsed.

## Tests

See `crates/overrust-compiler/tests/generics.rs` (errors, equality with
the hand-written concrete program, the formatter), `tests/cases/generics*`
(golden outputs and diagnostics) and `tests/behaviour/generics.ovr` (run
in the simulator in every optimisation mode).

## Decisions taken without the user (conservative)

* **Type arguments of a struct are never guessed.** A struct literal or
  associated function takes them from the expected type, the enclosing
  `impl`, an argument, or the source type of a field value (locals,
  globals, literals, other struct values). Anything else is E0540 with
  the fix, rather than a default.
* **`impl Pool<Number> { .. }` (one instance) is refused** (E0539);
  methods are per struct, for every type argument. A trait impl for a
  generic struct is likewise for every argument.
* **Bounds are checked at the call, not in the body.** The body is lowered
  with the real types (a template), so a method of `T` outside its bounds
  compiles when the type has it. Rust would refuse it; refusing needs a
  separate pass over the generic body that nothing else here has.
* **Methods of built-in types are found by the receiver's type** after
  lowering the receiver once. Names the compiler gives arrays and options
  (`push`, `sum`, `find`, `is_some`, ...) are not available to them
  (E0544), so no receiver is lowered twice. `&mut self` needs a struct.
* **`Any` cannot pick an impl.** A type parameter with a bound that is
  `Any` (an `Any` argument) is E0540: a value with no type has no impl of
  a trait. Inside a generic body a method a bound names never falls back
  to the catalog. An `Any` receiver of a plain `x.method()` is unchanged.
* **Struct results of generic calls are found from the source** (the
  arguments' types, as far as `peek_type` knows them) to decide whether a
  call gives a struct; when they cannot be, the call is lowered as a
  scalar and a struct there is E0333.
* A user enum without payload takes an `impl` and trait impls (it falls
  out of the built-in case); an enum with payloads already did.

## Qualification

* Existing outputs: every golden file, every pinned program
  (`closure_params_pins.tsv`) and every differential seed is unchanged;
  only new files were added under `tests/cases`.
* New tests: `tests/generics.rs` (24), `tests/behaviour/generics.ovr`
  (48 checks, every optimisation mode), `tests/cases/{generics,traits,
  impl_builtin,generic_structs}` with their `.err` pairs, the LSP hover
  test, and every other generated function in `tests/differential.rs`
  is now generic over its parameters' type.

## Limitations

* **A user method on a built-in type is looked up by the receiver's
  type.** Where that type is `Any` (a global declared `Any`, an `[Any]`
  element) the call is the catalog's function of that name if there is
  one, as for any `Any` receiver: `raw.magnitude()` with `impl Number {
  fn magnitude(..) }` is `Magnitude Of(raw)`. Advisory only, no warning.
  Inside a generic body with a bound it is refused instead (E0540).
* **Instances nest at most 32 deep** (`struct L<T> { b: L<L<T>> }` is
  E0334).
* A struct result is recognised from the source when a generic call is
  the receiver of a `let` (see above); a struct literal used directly as
  a method receiver whose type parameters come from its fields is not.
  Bind it with a `let` first.
