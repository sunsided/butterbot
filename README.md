# ButterBot in Rust

![An illustration of the ButterBot on a workbench](docs/butterbot.jpg)

> A Rust port of the [CircuitMess ButterBot] [firmware][upstream], with register maps and
> `embedded-hal` drivers for the chips on its board.

ButterBot is a small ESP32-S3 robot that listens, talks, sees and drives around. Its
[stock firmware][upstream] is C++ on ESP-IDF, published by CircuitMess under the MIT licence. This repository
rewrites it in Rust, piece by piece, and checks every piece on a real robot.

**Status: in progress.** The chip crates are published. The firmware runs on the robot and covers a good part
of what the stock firmware does; see the table under [Firmware](#firmware). It does not replace the stock
firmware yet.

## What is here

| Path | What |
|---|---|
| [`crates/`](crates) | Register maps and drivers for the board's I²C chips (`no_std`), plus the hardware-free parts of the firmware: audio decoding and effects, voice command table and matching. Tested on the host. |
| [`firmware/robot/`](firmware/robot) | The robot firmware: Rust `std` on ESP-IDF v5.5.3 for the ESP32-S3. |
| [`firmware/controller/`](firmware/controller) | The firmware of the controller, the handheld remote of the robot: begun. It starts the board, plays the intro from the pictures the stock firmware stored, finds the robot over Bluetooth with the bond the stock firmware made, and shows the home screen: batteries, the buttons for poke, summon, listen and shut up, and a window for what the robot does. A press on the joystick opens the list of everything the robot can be asked to do. The settings screen changes theme, brightness and the three settings of the robot, and keeps them in the place the stock firmware uses. As the stock firmware, the controller sends its settings to the robot at every connection. It switches itself off after the time without a button that is set there. A long press of the remote control button hands the robot to the joystick and shows the pictures of its camera, which the robot sends over a hidden Wi-Fi network of the controller. The lights blink as on the stock firmware: while it looks for the robot, for every report of the robot, and when the battery is very low. Ported from the [controller firmware][upstream-ctrl] of CircuitMess. |
| [`docs/hardware/`](docs/hardware) | The schematics of the robot and its modules, by CircuitMess, mirrored unchanged. Not covered by the licences of this repository. |
| [`FIRMWARE.md`](FIRMWARE.md) | The stock firmware images read from the robot, pinned by SHA-256. |
| [`Taskfile.dist.yaml`](Taskfile.dist.yaml) | Build, test and flash commands for [Task]. |

## The hardware

The robot has two boards: the head, which holds the processor and everything that senses and
speaks, and the base with the motors and the battery. Modules plug into the top of the head.
The part names below are from the schematics of CircuitMess in [`docs/hardware/`](docs/hardware)
and from the stock firmware.

**Head**

| Part | What it does |
|---|---|
| ESP32-S3R8 | Processor with Wi-Fi, Bluetooth LE and 8 MB of PSRAM |
| W25Q128 | 16 MB of flash: firmware, speech and vision models, sounds, settings |
| CH340C | USB to serial, for flashing and the log |
| OV3660 | Camera; the firmware reads pictures of 128 by 128 pixels. Its centre is the power button |
| PDM microphone, MAX98357A | Voice in, and the amplifier of the speaker |
| XL9555 | 16-bit I/O expander (TCA9555 compatible) on I²C: status light, amplifier, module pins |
| PCF8563 or BM8563 | Real-time clock on I²C |
| SC7A20 | Accelerometer on I²C: picked up, shaken, tipped over |

**Base**

| Part | What it does |
|---|---|
| APM32E030 | Microcontroller with its own firmware; the head talks to it over I²C at address 0x69 |
| TC1508S | Driver of the two track motors |
| Infrared distance sensors | One to the front, one to the floor (the edge of the desk) |
| Battery and TP4054 | Single cell, charged over USB-C; the base measures its voltage |

What to expect of the two distance sensors, as measured on one robot with this firmware:

- Each is an infrared LED with a photodiode at the bottom of the base, not in the head. The
  base compares what the photodiode sees with a reference it takes when scanning starts, and
  reports only a change. Until something changes, a reading says "unknown".
- The front sensor reports an obstacle at about contact distance: a sheet of paper has to
  nearly touch the base. It stops the robot at a wall, it does not see the wall coming.
- The sensor to the floor has three settings. "Reduced", the default of the stock firmware,
  takes a new reference at every change of the motors and ignores the sensor while the robot
  drives, so the robot does not stop at the edge of a table. "On" stops it there. On a plain
  white table under a desk lamp, "on" stopped the robot within a second in four of five
  moves, with nothing under it but table: the sensor switched to "no ground" while the robot
  rolled. The cause was not tracked down; a shadow that moves with the robot is the guess.
  Try "on" where you mean to use it before you rely on it.

**Modules**

A module plugs into a 20-pin connector with I²C, five I/O pins, one analog input and six
pins that tell the robot which module it is.

| Module | Part |
|---|---|
| LED | Six white LEDs |
| Temperature and humidity | AHT20 on I²C |
| Gas | MQ-135 on the analog input |
| Infrared | Receiver and transmitter, to learn and replay remote controls |
| Alarm | Motion sensor with a red and a green LED: red while off, green while armed |
| Perfboard | Empty, for own circuits |

The handheld controller is a separate device with its own firmware; it talks to the robot
over Bluetooth, and receives the camera picture over its own Wi-Fi network during remote
control.

## Chip crates

Each chip has a `-registers` crate with a typed register map, built on [`hardware-registers`],
and a driver crate on `embedded-hal` 1.0.

| Chip | Registers | Driver |
|---|---|---|
| TI TCA9555 16-bit I/O expander (also XL9555) | [`tca9555-registers`] | [`tca9555-ng`] |
| BM8563 real-time clock | [`bm8563-registers`] | [`bm8563`] |
| Silan SC7A20 accelerometer | [`sc7a20-registers`] | [`sc7a20`] |

They do not depend on the robot and work on any `embedded-hal` platform.

## Firmware

A port to pure Rust is not possible without losing features: voice recognition is Espressif's
closed-source esp-sr, and the radio stacks are binary blobs. The firmware is therefore a Rust
application on ESP-IDF that calls those parts through FFI. Everything CircuitMess wrote
themselves becomes Rust.

| Phase | Scope | State |
|---|---|---|
| R | Register maps and drivers | Done |
| 0a | ESP-IDF build with esp-sr; microphones into voice activity detection | Done: runs on the robot, detects speech |
| 0b | Bluetooth: GATT server and client with bonding | Done: bonds with a Linux host, bond survives a reset |
| 1 | Board bring-up: I²C, expander, clock, accelerometer, base board, power | Done |
| 2 | Audio out: clips, speech synthesis, effects | Done |
| 3 | Voice in: commands and phrase matching | Done: the robot recognizes the stock voice commands |
| 4 | Bluetooth: controller link and phone services | Controller link done: the stock controller drives the robot. The Android app connects, sets the clock and hands over notifications. Not ported: the Apple services (notifications, media, time), messages about what the robot does |
| 5 | Vision: camera, faces, objects | Done as parts: the camera works, the stock controller shows its picture during remote control, the robot finds, learns, recognizes and forgets a face, and names objects. They become behaviour in phase 6 |
| 6 | Behaviour: state machine and routines | In progress: the robot listens and answers commands, is driven by the stock controller with the camera picture, tells jokes, the time, dice and what it sees, knows its owner's face, notices modules (LED, temperature, alarm and gas working), complains about being picked up, talks on its own while idle, drives on voice commands, dances and wanders on its own, comes when called and looks for a person, remembers its settings, reports its battery, and switches itself off on command. The infrared module is written, with learning, replaying, forgetting and listing commands, but not yet tried with a remote control. It reads the notifications of an Android phone aloud; its music commands for the phone are written but not yet tried. Not ported: the same for an iPhone |

## Getting started

The chip crates need a stable Rust toolchain only:

```sh
task ci        # format check, clippy, tests
```

The firmware needs the Espressif toolchain:

```sh
cargo install espup ldproxy espflash
espup install
task robot:build
```

The first build downloads ESP-IDF and takes a while.

## Build settings

Some values are a matter of taste and have no setting in the controller. They are read
when the firmware is built, from `butterbot.nova`, a [NOVA](https://novafile.dev/) file
that git does not track. It has one section per device, `robot` and `controller`:

```sh
cp butterbot.example.nova butterbot.nova
```

| Field of `robot` | Meaning | Without the file |
|---|---|---|
| `gain` | Loudness of the speaker, 0 to 1 | 0.5 |
| `speed_limit` | Highest motor speed, in percent | 60 |
| `bottom_sensor` | `off`, `reduced` or `on`: how the sensor under the robot is used, set at every start of the robot. A controller with this firmware, or with stock firmware newer than 1.0.1, sends its own setting at every connection, which then counts. See [the hardware](#the-hardware) before choosing `on` | The stored setting counts |

| Field of `controller` | Meaning | Without the file |
|---|---|---|
| `joystick.horizontal`, `joystick.vertical` | The ADC readings `low`, `rest` and `high` between which an axis of the stick moves | What the stock firmware assumes: 717, 2048, 3379 |

No two joysticks are alike. With the stock numbers, the stick of one controller reached
only -67 to 93 sideways and -86 to 49 forward of 100, so the robot never got full speed.
The bring-up firmware (`task controller:flash BIN=bringup`) shows the readings of both
axes as `h` and `v`: note them at rest and at the four ends, and set the ends a little
inside what the stick reaches.

The schema `butterbot.novs` holds the fields and their limits; a value outside
them stops the build with a message.

## Flashing a robot

Back up the robot before the first flash. The tasks refuse to write to a board that has no
backup named `butterbot`, so another ESP32 on the same machine cannot be hit by accident.

```sh
task robot:backup NAME=butterbot PORT=/dev/ttyUSB0   # reads the whole flash, writes nothing
task robot:flash BIN=ble PORT=/dev/ttyUSB0           # writes the app only; BIN=voice|ble|bringup|tone|clip|speak|playback|listen|link|rc|camera|faces|recognize|objects|robot
task robot:monitor PORT=/dev/ttyUSB0
task robot:restore PORT=/dev/ttyUSB0                 # back to the newest backup
```

`robot:flash` replaces only the app. The stock bootloader, the partition table, the speech
and vision models and the settings stay as they are, so the robot must run stock firmware
v1.1 before. A backup holds the Bluetooth keys of the robot: keep `backups/` out of Git.

`FEATURES=power-button-check` builds in the start-up rule of the stock firmware: the robot
switches off again unless the power button is held for a second. A reset over the serial port
counts as a start without the button, so a robot with such a build can only be flashed while
the button is held. Leave the feature off during development.

This is unofficial firmware. Flashing it is at your own risk.

## Licence

The chip crates are licensed under EUPL-1.2, MIT or Apache-2.0, at your option.

The firmware and the `butterbot-*` crates are ports of the original firmware, which CircuitMess
publishes under the MIT licence. Protocol definitions, the phrase table of the voice commands,
the audio effects and the behaviour of the robot are taken from it. Its copyright notice and
licence are in [`LICENSE-CircuitMess.md`](LICENSE-CircuitMess.md) and apply to those parts; the
Rust code itself is offered under the same three licences as the chip crates.

The schematics and board layouts in [`docs/hardware/`](docs/hardware) are the work of CircuitMess and stay
theirs; none of the licences above applies to them. See the note in that directory.

The sound clips are decoded with [Symphonia](https://github.com/pdeljanov/Symphonia)
(MPL-2.0), used as an unmodified dependency.

Speech uses [flite](https://github.com/festvox/flite), vendored in `firmware/robot/vendor/flite` with the
patches of the original firmware. Its files carry their own licence notices (Carnegie Mellon
University and others, BSD-style); see `firmware/robot/vendor/README.md`.

This project is not affiliated with CircuitMess. ButterBot is their product; the original
firmware is at [CircuitMess/ButterBot-Firmware-Public][upstream].

[CircuitMess ButterBot]: https://circuitmess.com
[upstream]: https://github.com/CircuitMess/ButterBot-Firmware-Public
[upstream-ctrl]: https://github.com/CircuitMess/ButterBotCtrl-Firmware-Public
[Task]: https://taskfile.dev
[`hardware-registers`]: https://crates.io/crates/hardware-registers
[`tca9555-registers`]: https://crates.io/crates/tca9555-registers
[`tca9555-ng`]: https://crates.io/crates/tca9555-ng
[`bm8563-registers`]: https://crates.io/crates/bm8563-registers
[`bm8563`]: https://crates.io/crates/bm8563
[`sc7a20-registers`]: https://crates.io/crates/sc7a20-registers
[`sc7a20`]: https://crates.io/crates/sc7a20
