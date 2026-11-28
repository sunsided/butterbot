# Silan SC7A20 Accelerometer Registers

> A typed map of the SC7A20's I²C-accessible registers.

Named fields for the registers needed for polling and FIFO operation of the SC7A20 3-axis
accelerometer, built on [`hardware-registers`](https://crates.io/crates/hardware-registers): identification, control registers 1, 4 and 5, status, the
output registers, the FIFO registers and the interrupt 1 source.

## Source of the map

The SC7A20 is a functional replacement for the ST LIS3DH. Addresses, bit positions and field
encodings are taken from ST's LIS3DH register definitions, **not from an SC7A20 datasheet**.
The crate documentation lists which parts are confirmed on SC7A20 hardware and which are
assumed to match the LIS3DH.

The SC7A20H is a different chip despite the similar name.

See also the [`sc7a20`](https://crates.io/crates/sc7a20) driver.

## License

Copyright © 2026 Markus Mayer

Triple licensed under your choice of either of:

- European Union Public Licence, Version 1.2 ([LICENSE-EUPL](LICENSE-EUPL)
  or <https://joinup.ec.europa.eu/collection/eupl/eupl-text-eupl-12>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)
