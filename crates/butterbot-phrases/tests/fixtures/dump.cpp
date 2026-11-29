// Produces `phrases.tsv` and `picks.tsv` from the phrase table of the C++ firmware
// (`components/ButterBot-Common/src/Phrases.cpp`, with `Phrases.h` next to it).
//
// Build with an include directory that holds an empty `Log/Log.h`:
//
//   g++ -std=c++23 -O1 -ffp-contract=off -I <dir with Phrases.h> -I <dir with Log/Log.h> dump.cpp -o dump
//   ./dump
//
// `phrases.tsv`: one line per output of a phrase, in table order: number of the phrase,
// number of the output, bits of its probability (hex), whether it is rare (0 or 1), the
// spoken text, the shown text (empty if it is the spoken one).
//
// `picks.tsv`: one line per phrase that has outputs: number of the phrase, then the
// outputs `Phrases::get` picks in three rounds through all its outputs. `rand()` is
// replaced by the generator below, so that the picks can be repeated.

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

// The firmware's logging, not needed here.
#define DEFINE_LOG(name)
#define CMF_LOG(...)

// A generator the test can repeat: the low 31 bits of a 64-bit LCG (Knuth's MMIX numbers).
static uint64_t state = 1;
static int fixture_rand(){
	state = state * 6364136223846793005ULL + 1442695040888963407ULL;
	return (int) ((state >> 33) & 0x7fffffff);
}

// The table and its helper class are private to the firmware.
#define private public
#define rand fixture_rand
#include "Phrases.cpp"
#undef rand
#undef private

int main(){
	if(RAND_MAX != 0x7fffffff){
		fprintf(stderr, "RAND_MAX differs from the one of the robot\n");
		return 1;
	}

	const auto mappings = PhraseArrays::mappings();

	FILE* file = fopen("phrases.tsv", "wb");
	for(size_t phrase = 0; phrase < mappings.size(); phrase++){
		for(size_t output = 0; output < mappings[phrase].size(); output++){
			const auto& entry = mappings[phrase][output];
			uint32_t bits;
			memcpy(&bits, &entry.probability, sizeof(bits));
			fprintf(file, "%zu\t%zu\t%08x\t%d\t%s\t%s\n", phrase, output, bits, entry.rare ? 1 : 0, entry.pronounced, entry.shown);
		}
	}
	fclose(file);

	file = fopen("picks.tsv", "wb");
	for(size_t phrase = 0; phrase < mappings.size(); phrase++){
		if(mappings[phrase].empty()) continue;

		fprintf(file, "%zu", phrase);
		for(size_t pick = 0; pick < mappings[phrase].size() * 3; pick++){
			fprintf(file, "\t%d", (int) Phrases::get((Phrase) phrase));
		}
		fprintf(file, "\n");
	}
	fclose(file);

	return 0;
}
