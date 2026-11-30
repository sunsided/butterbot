#include "objects.h"

#include <new>
#include <tensorflow/lite/micro/micro_interpreter.h>
#include <tensorflow/lite/micro/micro_mutable_op_resolver.h>
#include <tensorflow/lite/schema/schema_generated.h>

struct objects_model {
    objects_model(const tflite::Model *model, uint8_t *pool, size_t pool_len) :
        interpreter(model, operations(), pool, pool_len)
    {
    }

    // The operations the model uses, as the C++ firmware registers them.
    tflite::MicroMutableOpResolver<14> &operations()
    {
        resolver.AddQuantize();
        resolver.AddSub();
        resolver.AddMul();
        resolver.AddDiv();
        resolver.AddAdd();
        resolver.AddRelu();
        resolver.AddSoftmax();
        resolver.AddConv2D();
        resolver.AddFullyConnected();
        resolver.AddPad();
        resolver.AddMean();
        resolver.AddReshape();
        resolver.AddAveragePool2D();
        resolver.AddDepthwiseConv2D();

        return resolver;
    }

    // Declared first: the interpreter keeps a reference to it.
    tflite::MicroMutableOpResolver<14> resolver;
    tflite::MicroInterpreter interpreter;
};

objects_model *objects_new(const void *model, uint8_t *pool, size_t pool_len)
{
    const tflite::Model *flatbuffer = tflite::GetModel(model);

    if (flatbuffer->version() != TFLITE_SCHEMA_VERSION) {
        return nullptr;
    }

    auto *prepared = new (std::nothrow) objects_model(flatbuffer, pool, pool_len);

    if (prepared != nullptr && prepared->interpreter.AllocateTensors() != kTfLiteOk) {
        delete prepared;
        return nullptr;
    }

    return prepared;
}

void objects_free(objects_model *model)
{
    delete model;
}

objects_bytes objects_input(objects_model *model)
{
    TfLiteTensor *tensor = model->interpreter.input(0);

    return {tensor->data.uint8, tensor->bytes};
}

objects_bytes objects_output(objects_model *model)
{
    TfLiteTensor *tensor = model->interpreter.output(0);

    return {tensor->data.uint8, tensor->bytes};
}

size_t objects_pool_used(objects_model *model)
{
    return model->interpreter.arena_used_bytes();
}

bool objects_run(objects_model *model)
{
    return model->interpreter.Invoke() == kTfLiteOk;
}
