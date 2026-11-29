// Generates effects-compressor.s16le and effects-speech.s16le from the C++ firmware.
//
// Put Compressor.{h,cpp} and Reverb.{h,cpp} from main/src/Audio of the C++ firmware
// (commit e3b8dd5) next to this file, then:
//
//   g++ -std=c++20 -O1 -ffp-contract=off -o ref effects-reference.cpp Compressor.cpp Reverb.cpp
//   ./ref
//
// and rename the two output files.

#include "Compressor.h"
#include "Reverb.h"
#include <cstdio>
#include <vector>
int main(){
	std::vector<int16_t> in(8000);
	uint32_t seed = 12345;
	for(int i = 0; i < 8000; i++){
		seed = seed * 1103515245u + 12345u;
		int32_t v = (int16_t)(seed >> 16);
		in[i] = (int16_t)(v * (i % 4000) / 4000);
	}
	auto c = in;
	Compressor comp; comp.process(c.data(), c.size());
	FILE* f = fopen("compressor.s16le", "wb"); fwrite(c.data(), 2, c.size(), f); fclose(f);
	auto s = in;
	Compressor comp2; Reverb rev; rev.setRoomSize(0.2f); rev.setDamping(0.8f); rev.setWet(0.05f);
	comp2.reset();
	for(size_t o = 0; o < s.size(); o += 512){ size_t n = std::min<size_t>(512, s.size() - o); comp2.process(s.data() + o, n); rev.process(s.data() + o, n); }
	f = fopen("speech.s16le", "wb"); fwrite(s.data(), 2, s.size(), f); fclose(f);
}
