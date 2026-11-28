# TI TCA9555 I/O Expander Driver

> A platform-agnostic driver for the TI TCA9555 16-bit I²C I/O expander.

Built on [`embedded-hal`](https://crates.io/crates/embedded-hal) 1.0 and [`tca9555-registers`](https://crates.io/crates/tca9555-registers). Also drives the XINLUDA XL9555 clone.

Both ports are handled as one `u16`: bits 0 to 7 are `P00` to `P07`, bits 8 to 15 are `P10`
to `P17`.

```rust,ignore
let mut io = tca9555_ng::Tca9555::new(i2c);

// P00 becomes an output driving high; the latch is written before the direction.
io.make_outputs(0x0001, 0x0001)?;
io.set_low(0x0001)?;

let levels = io.read_inputs()?;
```

Not included: `embedded-hal` pin handles, an async variant, and handling of the `INT` output.

## License

Copyright © 2026 Markus Mayer

Triple licensed under your choice of either of:

- European Union Public Licence, Version 1.2 ([LICENSE-EUPL](LICENSE-EUPL)
  or <https://joinup.ec.europa.eu/collection/eupl/eupl-text-eupl-12>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)
