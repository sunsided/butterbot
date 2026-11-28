# BM8563 Real-Time Clock Registers

> A typed map of the BM8563's I²C-accessible registers.

Named fields for all sixteen registers of the BM8563 real-time clock and calendar, built on
[`hardware-registers`](https://crates.io/crates/hardware-registers). Time and alarm values are exposed as BCD `tens` and `units` digits.

The map follows the register table and reset values of the BM8563 datasheet. The chip is a
clone of the NXP PCF8563 and shares its register map.

See also the [`bm8563`](https://crates.io/crates/bm8563) driver.

## License

Copyright © 2026 Markus Mayer

Triple licensed under your choice of either of:

- European Union Public Licence, Version 1.2 ([LICENSE-EUPL](LICENSE-EUPL)
  or <https://joinup.ec.europa.eu/collection/eupl/eupl-text-eupl-12>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)
