# Vendored sources

## flite

The flite speech synthesizer with the voice `cmu_us_kal16`, built as an ESP-IDF component.

- Origin: [festvox/flite][flite], version 2.2.
- Taken from: `components/flite` of [CircuitMess/ButterBot-Firmware-Public][upstream] at
  commit `e3b8dd5132cf53129d4c3a65ed06a26001824172`, copied unchanged. That copy holds only
  the files the voice needs, in a flattened directory layout.
- Licence: `flite/COPYING`, with `flite/ACKNOWLEDGEMENTS`. Both come from festvox/flite at
  commit `6c9f20dc915b17f5619340069889db0aa007fcdc`; the CircuitMess copy does not include
  them. The source files keep their original notices.

### Modifications

The licence asks that modifications are marked. Compared file by file with festvox/flite at
the commit above:

- 139 files are identical.
- 3 files were added by CircuitMess: `CMakeLists.txt`, `include/flite_version.h` (generated
  by flite's build otherwise) and `src/utils/cst_alloc_psram.c`, an allocator that puts the
  working memory into external RAM.
- 22 files differ. The larger changes are in `src/synth/cst_synth.c`, `include/cst_synth.h`,
  `src/lang/usenglish/usenglish.c`, `src/lang/usenglish/us_text.c`, `src/synth/flite.c` and
  `src/lang/cmu_us_kal16/cmu_us_kal16.c`; the rest are one-line changes in the files of
  `src/lang/usenglish`, `src/lang/cmulex` and in `src/synth/cst_ssml.c`.

Nothing was changed in this repository.

### Updating

Replace the directory with a newer export, from the repository root, and keep `COPYING` and
`ACKNOWLEDGEMENTS`:

```sh
git archive --prefix=flite/ <commit>:components/flite | tar -x -C firmware/vendor
```

[flite]: https://github.com/festvox/flite
[upstream]: https://github.com/CircuitMess/ButterBot-Firmware-Public

## faces

Not vendored code: a C interface, written for this repository, to the face detection of
Espressif (`espressif/esp-dl`, `espressif/human_face_detect`, `espressif/human_face_recognition`),
which is C++. The build downloads those components in the versions the C++ firmware uses;
`faces/idf_component.yml` lists them.

## objects

Not vendored code: a C interface, written for this repository, to TensorFlow Lite Micro
(`espressif/esp-tflite-micro`), which is C++. The build downloads it in the version the C++
firmware uses. `objects/idf_component.yml` also pins `espressif/esp-nn` to the version of
the C++ firmware: with a newer one the model was five times slower on the robot.
