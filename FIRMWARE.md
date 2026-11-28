# Stock firmware

Two images of the stock firmware were read from the robot with `task firmware:backup`
(`espflash read-flash` 4.7.0, whole 16 MB flash from offset `0x0`). They are the rollback images
and the reference for the port.

The images are **not in this repository**. They hold Bluetooth keys of the robot in the NVS
partition, and the firmware contains third-party parts whose licences do not clearly allow
publishing it here. They live in the gitignored `backups/` folder; this file pins their hashes.

| | Factory | Updated |
|---|---|---|
| File in `backups/butterbot-<mac>/` | `20261128-221349.bin` | `20261128-223135.bin` |
| SHA-256 of the whole dump | `df6bf239094fe6c3c0a51f6cae9ec2af58794f9584ea96e5cb27c78b49877719` | `7230baabe3ad18c0d495ecde73bb33b946a9a02a44f67ab26403aef7ace2ac3d` |
| App version | `7d4e168` | `9b43cd4` |
| App built | Sep 3 2026 | Oct 22 2026 |
| ESP-IDF | `v5.5.3` | `v5.5.3-dirty` |
| Partition layout | upstream `v1.0.5` | upstream `v1.1` |
| Public equivalent | none | upstream release `v1.1` |

Both dumps come from the same robot, an ESP32-S3 revision v0.2. Neither uses flash encryption:
bootloader, partition table and app are readable.

The SHA-256 of a whole dump only matches this one robot, because it covers the NVS partition.
The partition tables below pin everything else.

## Factory image, `7d4e168`

What the robot shipped with. The commit `7d4e168` is not in the public upstream repository, and
the image differs from the upstream release `v1.0.5` (app `4530aad-dirty`) in the app, the
bootloader, the speech models and the file system. This dump is the only copy.

Its NVS partition holds the Bluetooth bond of the robot: long-term keys, identity keys and the
address of the paired device.

| Partition | Offset | Size | SHA-256 |
|---|---|---|---|
| bootloader | `0x0` | `0x8000` | `b047ed1b20794537dc42eb94449dece2e363c9f74b0d87d2260709554b749726` |
| partition table | `0x8000` | `0x1000` | `ffceada56554be3ee651a298d5d4974610d38097fb519f615f6b9301b62cd498` |
| `nvs` | `0x9000` | `0x6000` | differs per robot, not pinned |
| `factory` | `0x10000` | `0x83c000` | `3c34d4a08a6ddec19bb6d548fb610fd799fc207aca22d0ae7dc8a1b30e94f253` |
| `model` | `0x84c000` | `0x33b400` | `e1a2d00a6fcbb48dfef0d97a7198a2dcce9f6ec732879d0ab32f6cdbed335034` |
| `storage` | `0xb88000` | `0x35000` | `adb5276e3661da08ba9880ae150a53cd26083ac3d4f2a758b9f640562025b443` |
| `human_face_det` | `0xbbd000` | `0x32000` | `514f370421f78e78c00e8b867a69a3a24ea93ae45a49d0ddc0038c9972fa0b88` |
| `human_face_feat` | `0xbef000` | `0x13c400` | `4911d99731af4020200771f7d6f5a2ababecbf7599d3ad1e98a0eb15a161f04b` |
| `objdet` | `0xd2c000` | `0x299000` | `1c75f354cea1d4b8b785573b8de8fd7f43f17e0a82f203924f66ab23306a5d7c` |


## Updated image, `9b43cd4`

The robot after the official update. Outside the NVS partition it is byte-identical to the
upstream release file `ButterBot-v1.1.bin`
(SHA-256 `a21dee1f38ebe46af3acb45cb7ac4ebc891764e2bc06788fb80a245f81cbed34`, 16,743,576 bytes;
the dump is erased flash from there on). The update wiped the NVS partition, so this dump holds
no bond.

`factory` grew from 8432K to 8640K, which moved every partition behind it by `0x34000`.
`firmware/partitions.csv` is this layout.

| Partition | Offset | Size | SHA-256 |
|---|---|---|---|
| bootloader | `0x0` | `0x8000` | `4c15598b06785ac01d7b4e3bd3afc05bf59cf4ba614d717ecbfb5d3f7ddcc715` |
| partition table | `0x8000` | `0x1000` | `3396588c307112191bbc6d91e9b45c778a65a38f166d59d3a1f951532247b82c` |
| `nvs` | `0x9000` | `0x6000` | differs per robot, not pinned |
| `factory` | `0x10000` | `0x870000` | `d945d6f1b5a1bf39a72e6a06fc955be180395e9ba3f3ff2d5eb65f30dfeda01e` |
| `model` | `0x880000` | `0x33b400` | `4a5688d3823f327e4673b7b043a5745343fc8094ef4e1166583559d043698b24` |
| `storage` | `0xbbc000` | `0x35000` | `36c0ca6e0323d4b282770f71795aee0a6eeae191cede1c6555d61b3f35b5786c` |
| `human_face_det` | `0xbf1000` | `0x32000` | `514f370421f78e78c00e8b867a69a3a24ea93ae45a49d0ddc0038c9972fa0b88` |
| `human_face_feat` | `0xc23000` | `0x13c400` | `4911d99731af4020200771f7d6f5a2ababecbf7599d3ad1e98a0eb15a161f04b` |
| `objdet` | `0xd60000` | `0x299000` | `1c75f354cea1d4b8b785573b8de8fd7f43f17e0a82f203924f66ab23306a5d7c` |


## Restoring

`task firmware:restore` writes the newest dump in `backups/butterbot-<mac>/` back to the robot,
which is the updated image. Without a dump, the same state comes from upstream:

```sh
espflash write-bin --baud 921600 0x0 ButterBot-v1.1.bin
```

The factory image has to be written by hand:

```sh
espflash write-bin --baud 921600 0x0 backups/butterbot-<mac>/20261128-221349.bin
```

Neither restore has been tried on the robot.
