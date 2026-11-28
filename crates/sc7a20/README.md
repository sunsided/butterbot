# Silan SC7A20 Accelerometer Driver

> A platform-agnostic driver for the SC7A20 3-axis accelerometer.

Built on [`embedded-hal`](https://crates.io/crates/embedded-hal) 1.0 and [`sc7a20-registers`](https://crates.io/crates/sc7a20-registers). The SC7A20 is a functional replacement for
the ST LIS3DH.

The driver runs the chip in one fixed configuration: normal mode (10-bit data), ±2 g, 100 Hz,
block data update. Samples are returned in g.

```rust,ignore
let mut accel = sc7a20::Sc7a20::new(i2c);
accel.init(&mut delay)?;

let sample = accel.read_sample()?;

accel.start_fifo()?;
let mut samples = [sc7a20::Sample::default(); sc7a20::FIFO_DEPTH];
let count = accel.read_fifo(&mut samples)?;
```

Not included: other ranges, rates and resolutions, interrupt configuration, and SPI. The
register map behind the driver comes from the LIS3DH definitions; see the registers crate.

## License

Copyright © 2026 Markus Mayer

Triple licensed under your choice of either of:

- European Union Public Licence, Version 1.2 ([LICENSE-EUPL](LICENSE-EUPL)
  or <https://joinup.ec.europa.eu/collection/eupl/eupl-text-eupl-12>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)
