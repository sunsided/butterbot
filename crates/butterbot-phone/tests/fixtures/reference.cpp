// Produces `frames.tsv` and `fields.tsv`: what the C++ firmware makes of lines from the
// phone app.
//
// `findFrameEnd` and `splitProtocolMsg` are copied from `main/src/Phone/Android.cpp` of the
// C++ firmware; only the buffer type differs (a plain vector instead of one in PSRAM). The
// inputs are made up here: a few by hand and many from a fixed pseudo-random sequence over
// the characters that matter to the format. No input comes from a real phone.
//
//   g++ -std=c++20 -O1 reference.cpp -o reference && ./reference frames > frames.tsv
//                                                 && ./reference fields > fields.tsv
//
// Each line is the input in hex, a tab, and the result: for frames the offset after the
// frame or `-` if it is incomplete; for fields their values in hex, separated by commas
// (`.` for no fields at all).

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <optional>
#include <string>
#include <vector>

using Buffer = std::vector<uint8_t>;

static std::optional<Buffer::const_iterator> findFrameEnd(const Buffer& buf){
	auto it = buf.cbegin();
	while(true){
		auto p = it;
		size_t value = 0;
		bool isNumber = false;
		while(p != buf.cend() && *p >= '0' && *p <= '9'){
			isNumber = true;
			value = value * 10 + (*p - '0');
			++p;
		}

		if(isNumber && p != buf.cend() && *p == ':'){
			++p;
			if((size_t) std::distance(p, buf.cend()) < value) return std::nullopt;
			it = p + value;
		}else{
			while(it != buf.cend() && *it != ';' && *it != '\n') ++it;
			if(it == buf.cend()) return std::nullopt;
		}

		if(it == buf.cend()) return std::nullopt;
		if(*it == '\n') return it + 1;
		// *it == ';'
		++it;
	}
}

static std::vector<std::string> splitProtocolMsg(const std::string& s, char delim = ';'){
	std::vector<std::string> out;
	out.reserve(static_cast<size_t>(std::count(s.begin(), s.end(), delim)) + 1);

	size_t i = 0;
	const size_t n = s.size();

	while(i < n){
		if(s[i] == delim){
			out.emplace_back("");
			++i;
			continue;
		}

		size_t numStart = i;
		int value = 0;
		bool isNumber = false;

		while(i < n && s[i] >= '0' && s[i] <= '9'){
			isNumber = true;
			value = value * 10 + (s[i] - '0');
			++i;
		}

		if(isNumber && i < n && s[i] == ':'){
			++i;
			out.emplace_back(s.substr(i, value));
			i += value;
			if(i < n && s[i] == delim){
				++i;
			}
		}else{
			i = numStart;
			size_t start = i;
			while(i < n && s[i] != delim){
				++i;
			}
			out.emplace_back(s.substr(start, i - start));
			if(i < n && s[i] == delim){
				++i;
			}
		}
	}

	if (!s.empty() && s.back() == delim){
        out.emplace_back("");
    }

	return out;
}

static void hex(const std::string& s){
	for(unsigned char c : s) printf("%02x", c);
}

static std::vector<std::string> inputs(){
	std::vector<std::string> list = {
		"", "\n", "hello;1\n", "hello;1", "time;1700000000;-480\n", "findPhoneStopAck\n",
		"notifAdd;7;5:Hello;11:line1\nline2;3:app;;1;2:OK;4:Nope\n",
		"notifAdd;7;5:a;b;c;x\n", "notifDel;12\nnotifDel;13\n", "a;;b\n", ";\n", "a;\n",
		"3:ab\n", "3:abc", "3:abc\n", "3:abcd\n", "0:\n", "0:;x\n", "12\n", "12:\n",
		"mediaInfo;4:So;g;6:Artist;0:;3:app\n", "x;2:\n\n\n", "1:;\n", "9x:a\n", ":a;b\n",
		"callIncoming;3;4:Anna;+123\n", "a\nb\n", "  hello;1 \r\n", "5:ab\ncd\n",
	};

	// The characters that decide how a line is cut, plus two ordinary ones.
	static const char alphabet[] = "0123:;\nab ";
	uint32_t state = 0x1234567;
	auto next = [&state](){
		state = state * 1664525u + 1013904223u;
		return state >> 16;
	};

	for(int n = 0; n < 3000; n++){
		std::string s;
		const size_t length = next() % 20;
		for(size_t i = 0; i < length; i++) s += alphabet[next() % (sizeof(alphabet) - 1)];

		// A length of ten digits and more overflows the `int` of `splitProtocolMsg`, which
		// leaves its result open.
		size_t digits = 0;
		bool tooLong = false;
		for(char c : s){
			digits = (c >= '0' && c <= '9') ? digits + 1 : 0;
			tooLong |= digits > 9;
		}
		if(tooLong) continue;

		list.push_back(s);
	}

	return list;
}

int main(int argc, char** argv){
	const bool frames = argc > 1 && strcmp(argv[1], "frames") == 0;

	for(const std::string& input : inputs()){
		hex(input);
		printf("\t");

		if(frames){
			const Buffer buf(input.begin(), input.end());
			const auto end = findFrameEnd(buf);
			if(end) printf("%d", (int) std::distance(buf.cbegin(), *end));
			else printf("-");
		}else{
			const auto fields = splitProtocolMsg(input);
			if(fields.empty()) printf(".");
			for(size_t i = 0; i < fields.size(); i++){
				if(i != 0) printf(",");
				hex(fields[i]);
			}
		}

		printf("\n");
	}
}
