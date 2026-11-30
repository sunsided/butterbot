# Vendored sources

## fonts

The two pixel fonts of the controller as LVGL font tables, built as an ESP-IDF component:
`lv_font_butter` for text and `lv_font_butter_clock` for the clock.

- Taken from: `main/src/Fonts` of [CircuitMess/ButterBotCtrl-Firmware-Public][upstream-ctrl]
  at commit `199bc638d7cffc83e2c0b8baa8e22da8a9be996c`, copied unchanged.
- Licence: MIT, Copyright (c) 2026 CircuitMess d.o.o., as the rest of that repository; see
  `LICENSE-CircuitMess.md` at the root of this repository. The headers of the files name the
  TrueType fonts they were made from (`5px-new.ttf` and the one of the clock); those are not
  part of either repository.
- Added here: `CMakeLists.txt` and `include/butter_fonts.h`, which declares the two fonts.

[upstream-ctrl]: https://github.com/CircuitMess/ButterBotCtrl-Firmware-Public
