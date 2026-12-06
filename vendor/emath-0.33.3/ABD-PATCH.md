# Local emath patch

This is the published `emath 0.33.3` source, used through `[patch.crates-io]` in
the root manifest. Only `src/smart_aim.rs` changes library behavior. The public
API and the rest of the egui dependency versions stay the same.

The 15-digit conversion could round an upper endpoint into a 16-digit integer,
drop its leading digit and reverse the endpoints, triggering `Bug in smart aim
code`. The reproducer is `best_in_range_f64(0.0799999999999996,
0.09999999999999995)`. The debug application was affected while dragging numeric
inputs.

- Backport the upstream 16-digit precision correction and its reproducer from
  [emath smart_aim](https://github.com/emilk/egui/blob/main/crates/emath/src/smart_aim.rs).
- Guard scaled values before fixed-width decimal conversion, including scaling
  overflow for subnormal inputs; use a valid endpoint when no safe conversion is
  possible.
- Keep rounded results inside the requested interval, including exponents
  rounded to an integer at floating-point boundaries.
- Test all finite power-of-ten boundaries, neighboring representable values,
  reversed and negative intervals, and retain upstream tests and assertions.

Related upstream report: [egui #7747](https://github.com/emilk/egui/issues/7747).

Validation: `cargo test --offline -p emath --lib` and the application's numeric
drag regression. Remove this patch only after the replacement dependency passes
these cases. MIT and Apache licenses from the upstream 0.33.3 tag are included.
