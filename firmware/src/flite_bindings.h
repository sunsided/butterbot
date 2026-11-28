// Declarations of the flite speech synthesizer for bindgen.

#include "flite.h"

// The voice has no header of its own; the C++ firmware declares these by hand as well.
cst_voice *register_cmu_us_kal16(const char *voxdir);
void unregister_cmu_us_kal16(cst_voice *voice);
