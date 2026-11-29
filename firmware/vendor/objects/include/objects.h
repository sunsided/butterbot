// C interface to TensorFlow Lite Micro, which is C++, for the model that names objects.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// The model, ready to run.
typedef struct objects_model objects_model;

// A block of bytes the model owns: its input or its output.
typedef struct {
    uint8_t *data;
    size_t len;
} objects_bytes;

// Prepares the model in the flatbuffer at `model`. `pool` is `pool_len` bytes of working
// memory. Both have to stay valid and in place until `objects_free`. Returns null if the
// flatbuffer has another schema version than this library, if the pool is too small, or if
// there is no memory.
objects_model *objects_new(const void *model, uint8_t *pool, size_t pool_len);

// Releases the model. Null is allowed.
void objects_free(objects_model *model);

// The input of the model, to be filled before `objects_run`.
objects_bytes objects_input(objects_model *model);

// The output of the model, valid after `objects_run`.
objects_bytes objects_output(objects_model *model);

// How many bytes of the pool the model uses.
size_t objects_pool_used(objects_model *model);

// Runs the model on its input. Returns whether that worked.
bool objects_run(objects_model *model);

#ifdef __cplusplus
}
#endif
