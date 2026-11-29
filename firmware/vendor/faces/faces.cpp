#include "faces.h"

#include <human_face_detect.hpp>
#include <new>

struct faces_detector {
    HumanFaceDetect model;
};

faces_detector *faces_detector_new(void)
{
    return new (std::nothrow) faces_detector();
}

void faces_detector_free(faces_detector *detector)
{
    delete detector;
}

size_t faces_detect(faces_detector *detector, const uint8_t *pixels, uint16_t width, uint16_t height,
                    faces_box *boxes, size_t capacity)
{
    // The detector reads the picture only; its interface is not const-correct.
    const dl::image::img_t picture = {const_cast<uint8_t *>(pixels), width, height, dl::image::DL_IMAGE_PIX_TYPE_RGB565};
    const auto &found = detector->model.run(picture);

    size_t count = 0;

    for (const auto &face : found) {
        if (count < capacity && face.box.size() >= 4) {
            boxes[count] = {face.box[0], face.box[1], face.box[2], face.box[3], face.score};
        }

        count++;
    }

    return count;
}
