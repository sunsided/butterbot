# TI TCA9555 I/O Expander Registers

> A typed map of the TCA9555's I²C-accessible registers.

Named fields for the eight port registers of the TI TCA9555 16-bit I/O expander, built on
[`hardware-registers`](https://crates.io/crates/hardware-registers). The XINLUDA XL9555 is a drop-in clone with the same map.

The map follows the TI datasheet [SCPS200E](https://www.ti.com/lit/ds/symlink/tca9555.pdf)
(July 2009, revised April 2019): command bytes `0x00` to `0x07`, the power-up defaults, and
the pairing of the port 0 and port 1 registers.

See also the [`tca9555-ng`](https://crates.io/crates/tca9555-ng) driver.

## License

Copyright © 2026 Markus Mayer

Triple licensed under your choice of either of:

- European Union Public Licence, Version 1.2 ([LICENSE-EUPL](LICENSE-EUPL)
  or <https://joinup.ec.europa.eu/collection/eupl/eupl-text-eupl-12>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)
