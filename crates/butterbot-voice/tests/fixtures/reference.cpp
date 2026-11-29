// Runs the fuzzy matcher of the C++ firmware on the host and writes reference data.
//
// Needs from the C++ firmware (commit e3b8dd5): lines 13-318 of main/src/Audio/AudioFrontend.cpp
// as matcher_ns.inc, lines 773-843 as matcher_fn.inc, the headers of components/ButterBot-Common
// and a Log/Log.h that defines DEFINE_LOG and CMF_LOG as empty.
//
//   g++ -std=c++23 -O1 -ffp-contract=off -I. -o harness harness.cpp && ./harness
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <limits>
#include <span>
#include <string>
#include <vector>
#include "Scenarios.h"

struct AudioFrontend {
	static constexpr float DefaultFuzzyThreshold = 0.2f;
	struct Phrase {
		const char* string;
		const char* phonemes;
		const char* fuzzyCore = nullptr;
		float fuzzyThreshold = DefaultFuzzyThreshold;
		const void* action = nullptr;
	};
	std::vector<Phrase> speechPhrases;
	int fuzzyMatch(const std::string& transcript);
};
#include "matcher_ns.inc"
#include "matcher_fn.inc"

static uint32_t seed = 2026;
static uint32_t rnd(uint32_t n){ seed = seed * 1103515245u + 12345u; return (seed >> 16) % n; }

int main(){
	AudioFrontend fe;
	fe.speechPhrases.push_back({ "cancel", "KaNScL", "KaNScL" });
	fe.speechPhrases.push_back({ "nevermind", "NfVkMiND", "NfVkMiND" });
	FILE* table = fopen("activations.tsv", "w");
	for(const auto& a : activations){
		fe.speechPhrases.push_back({ a.string, a.phonemes, a.fuzzyCore, a.fuzzyThreshold });
		fprintf(table, "%d\t%d\t%s\t%s\t%s\t%.9g\n", (int)a.scenario, (int)a.scenarioData.raw, a.string, a.phonemes, a.fuzzyCore ? a.fuzzyCore : "", (double)a.fuzzyThreshold);
	}
	fclose(table);

	const char alphabet[] = "abcdefgikmnotuwPBTDKGFVSZsrvjhpqMNlLRWY";
	FILE* out = fopen("matches.tsv", "w");
	for(size_t p = 0; p < fe.speechPhrases.size(); ++p){
		for(int variant = 0; variant < 6; ++variant){
			std::string t = fe.speechPhrases[p].phonemes;
			// Variant 0 is the phrase itself; the others get more and more errors.
			for(int e = 0; e < variant; ++e){
				if(t.empty()) break;
				const size_t at = rnd(t.size());
				switch(rnd(3)){
					case 0: t.erase(at, 1); break;
					case 1: t[at] = alphabet[rnd(sizeof(alphabet) - 1)]; break;
					default: t.insert(at, 1, alphabet[rnd(sizeof(alphabet) - 1)]); break;
				}
			}
			const std::string stripped = stripSpaces(t.c_str());
			const size_t other = rnd(fe.speechPhrases.size());
			const auto& o = fe.speechPhrases[other];
			fprintf(out, "%s\t%d\t%zu\t%.9g\t%.9g\n", t.c_str(), fe.fuzzyMatch(t), other,
				(double)phraseDistance(stripped, weighPhonemes(o.phonemes, o.fuzzyCore)), (double)coreFit(stripped, o.fuzzyCore));
		}
	}
	fclose(out);
}
