# Qualification: OverPy rule names, pages, element counts, nested switches (Phase II D5)

_2026-12-04, commit `37642b2` (`feat: OverPy rule prefix templates, @NewPage,
#!debugElementCount; nested switches migrate (D5)`). Evidence only: what the
commit builds and the tests that cover it. No game check was made for D5._

## What it builds

* **`#!rulePrefixTemplate EXPR`** names every rule, those before the directive
  too. `EXPR` is evaluated for each rule at compile time, with `$rule`,
  `$prefix`, `$file`, `$path` (from the main file's folder, without `.opy`), each
  also as `…Upper`, `…Lower` and `…Title`, and `$isDelimiter`. The accepted
  expressions are strings and f-strings, numbers, `true`/`false`/`null`,
  `x if c else y`, `and`/`or`, `not`, `==`, `!=`, arithmetic and
  `"…".format(…)`. Anything else, or a value that is not a string, is E0980. A
  second template is E0979. With nothing after the directive a rule is named
  `[{$pathTitle}] name`.
* **Default names** follow OverPy's observed rule: a rule without a name and a
  `@Delimiter` rule keep their own name under a `#!rulePrefix`.
* **`@NewPage`**: empty disabled rules are added before the rule so that it
  starts a page of 100 rules in the editor's list.
* **`#!debugElementCount`**: the output starts with a comment giving the
  program's elements and each rule's; each rule, condition and action is
  followed by a `// n elements` comment. The counts are OverRust's, of the
  optimised output. Without the directive nothing is written.
* **Nested switches**: a switch inside a case is decompiled as a `match` of its
  own (`decompile/switch.rs`), and `migrate` lowers a nested `switch` as a
  `match` arm (`overpy/lower/tests.rs`). Other switches keep the literal form.

## Tests

`crates/overrust-compiler/src/overpy/lower/rule_names.rs` (seven unit tests):
`the_default_names_as_overpy_does`, `an_empty_template_names_rules_by_their_path`,
`variables_and_their_cases`, `title_case_as_observed`,
`the_bastion_template_is_the_default`, `expressions_as_observed`,
`refusals_as_observed`.

`crates/overrust-compiler/src/overpy/lower/tests.rs` (added by the commit):
`rules_without_a_name_and_delimiters_take_no_prefix`,
`a_rule_prefix_template_names_every_rule`,
`rule_prefix_templates_see_the_rules_file_and_path`,
`a_rule_prefix_template_is_checked` (E0979 and E0980),
`new_page_starts_a_page_of_100_rules`,
`debug_element_count_writes_the_counts`,
`a_switch_in_a_case_migrates_to_a_match_in_an_arm`.

## Not checked

* **In game.** Nothing here was pasted into the game. The names and pages
  only show in the Workshop editor, and no paste was made to see them.
* **OverPy comparison.** The black-box comparisons against OverPy 9.7 (rule
  names of probe programs, and the OverPy corpus) are in the evidence store
  (`C:\OverRust-durable\qual\overpy-d5-2026-12-04\`), not in this repository.
  The tests above pin what those probes recorded; they do not repeat the
  comparison.
* **OverPy's behaviour outside the observed cases.** `"…".format` accepts a
  lone `}` and mixed numbering, which Python would refuse; OverPy's behaviour
  there was not observed.
* **`#!writeToOutputFile`** stays ignored: it only changes where OverPy writes
  its output.
