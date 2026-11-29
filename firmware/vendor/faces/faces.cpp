#include "faces.h"

#include <human_face_detect.hpp>
#include <human_face_recognition.hpp>
#include <list>
#include <new>
#include <string>

struct faces_detector {
    HumanFaceDetect model;
};

struct faces_recognizer {
    // The library takes the path as `char *` and copies it.
    explicit faces_recognizer(std::string path) : path(std::move(path)), model(this->path.data()) {}

    std::string path;
    HumanFaceRecognizer model;
};

namespace {

// The picture as the library wants it. It reads the pixels only; its interface is not
// const-correct.
dl::image::img_t picture_of(const uint8_t *pixels, uint16_t width, uint16_t height)
{
    return {const_cast<uint8_t *>(pixels), width, height, dl::image::DL_IMAGE_PIX_TYPE_RGB565};
}

// Copies at most `capacity` boxes out and returns how many faces there are.
size_t copy_boxes(const std::list<dl::detect::result_t> &found, faces_box *boxes, size_t capacity)
{
    size_t count = 0;

    for (const auto &face : found) {
        if (count < capacity && face.box.size() >= 4) {
            boxes[count] = {face.box[0], face.box[1], face.box[2], face.box[3], face.score};
        }

        count++;
    }

    return count;
}

} // namespace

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
    return copy_boxes(detector->model.run(picture_of(pixels, width, height)), boxes, capacity);
}

faces_recognizer *faces_recognizer_new(const char *path)
{
    return new (std::nothrow) faces_recognizer(path);
}

void faces_recognizer_free(faces_recognizer *recognizer)
{
    delete recognizer;
}

int faces_known(faces_recognizer *recognizer)
{
    return recognizer->model.get_num_feats();
}

bool faces_forget(faces_recognizer *recognizer)
{
    return recognizer->model.clear_all_feats() == ESP_OK;
}

faces_outcome faces_look(faces_detector *detector, faces_recognizer *recognizer, const uint8_t *pixels,
                         uint16_t width, uint16_t height, faces_box *boxes, size_t capacity)
{
    const auto picture = picture_of(pixels, width, height);
    const auto &found = detector->model.run(picture);
    faces_outcome outcome = {copy_boxes(found, boxes, capacity), false, 0.0f};

    // As the C++ firmware: without faces in view or in store there is nothing to compare.
    if (found.empty() || recognizer->model.get_num_feats() <= 0) {
        return outcome;
    }

    const auto matches = recognizer->model.recognize(picture, found);

    if (!matches.empty()) {
        outcome.matched = true;
        outcome.similarity = matches.front().similarity;
    }

    return outcome;
}

faces_outcome faces_learn(faces_detector *detector, faces_recognizer *recognizer, const uint8_t *pixels,
                          uint16_t width, uint16_t height, faces_box *boxes, size_t capacity)
{
    const auto picture = picture_of(pixels, width, height);
    const auto &found = detector->model.run(picture);
    faces_outcome outcome = {copy_boxes(found, boxes, capacity), false, 0.0f};

    if (!found.empty()) {
        outcome.matched = recognizer->model.enroll(picture, found) == ESP_OK;
    }

    return outcome;
}
