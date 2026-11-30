// C interface to the face models of Espressif, which are C++ classes.
//
// The models come from the partitions `human_face_det` and `human_face_feat` of the robot.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// A face detector with its model loaded.
typedef struct faces_detector faces_detector;

// A face in a picture: a box in pixels, and how sure the detector is (0 to 1).
typedef struct {
    int left;
    int top;
    int right;
    int bottom;
    float score;
} faces_box;

// Loads the model. Returns null if there is no memory for the detector.
faces_detector *faces_detector_new(void);

// Unloads the model. Null is allowed.
void faces_detector_free(faces_detector *detector);

// Searches a picture for faces. `pixels` holds `width` * `height` pixels in RGB565, two
// bytes each, as the camera delivers them. Writes at most `capacity` boxes to `boxes` and
// returns how many faces the detector found, which can be more than `capacity`.
size_t faces_detect(faces_detector *detector, const uint8_t *pixels, uint16_t width, uint16_t height,
                    faces_box *boxes, size_t capacity);

// The faces the robot knows, with the model that tells faces apart.
typedef struct faces_recognizer faces_recognizer;

// What a search with recognition gave.
typedef struct {
    // How many faces the detector found; can be more than the capacity given.
    size_t found;
    // `faces_look`: whether the largest face is a known one.
    // `faces_learn`: whether the largest face was stored.
    bool matched;
    // `faces_look`: how alike the face and the best stored one are, 0 to 1, if `matched`.
    float similarity;
} faces_outcome;

// Loads the model and the known faces from the file at `path`, a null-terminated string.
// Creates the file, without faces, if it does not exist. Returns null if there is no
// memory.
faces_recognizer *faces_recognizer_new(const char *path);

// Unloads the model and the known faces; the file stays. Null is allowed.
void faces_recognizer_free(faces_recognizer *recognizer);

// The number of known faces.
int faces_known(faces_recognizer *recognizer);

// Forgets all known faces, in the file too. Returns whether that worked.
bool faces_forget(faces_recognizer *recognizer);

// Like `faces_detect`, and then compares the largest face found with the known ones.
faces_outcome faces_look(faces_detector *detector, faces_recognizer *recognizer, const uint8_t *pixels,
                         uint16_t width, uint16_t height, faces_box *boxes, size_t capacity);

// Like `faces_detect`, and then stores the largest face found as a known one, in the file
// too.
faces_outcome faces_learn(faces_detector *detector, faces_recognizer *recognizer, const uint8_t *pixels,
                          uint16_t width, uint16_t height, faces_box *boxes, size_t capacity);

#ifdef __cplusplus
}
#endif
