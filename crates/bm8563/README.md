# BM8563 Real-Time Clock Driver

> A platform-agnostic driver for the BM8563 real-time clock and calendar.

Built on [`embedded-hal`](https://crates.io/crates/embedded-hal) 1.0 and [`bm8563-registers`](https://crates.io/crates/bm8563-registers). The BM8563 is a clone of the NXP PCF8563.

```rust,ignore
let mut rtc = bm8563::Bm8563::new(i2c);
rtc.init()?;

rtc.write_datetime(&bm8563::DateTime {
    year: 2026, month: 11, day: 28, weekday: 6,
    hours: 12, minutes: 34, seconds: 56,
})?;

let now = rtc.read_datetime()?;
```

Years run from 1900 to 2099: the century flag of the chip is set for 20xx and cleared for
19xx. The chip does not toggle the flag by itself.

Alarm, timer and clock output have no dedicated methods; use `read_register` and
`write_register` with the types from the registers crate.

## License

Copyright © 2026 Markus Mayer

Triple licensed under your choice of either of:

- European Union Public Licence, Version 1.2 ([LICENSE-EUPL](LICENSE-EUPL)
  or <https://joinup.ec.europa.eu/collection/eupl/eupl-text-eupl-12>)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)
