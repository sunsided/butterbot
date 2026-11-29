// C interface to the face models of Espressif, which are C++ classes.
//
// The models come from the partitions `human_face_det` and `human_face_feat` of the robot.
#pragma once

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

#ifdef __cplusplus
}
#endif
