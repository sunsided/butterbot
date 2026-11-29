// Produces `crop.bin` and `rule.bin` from the object detection of the C++ firmware
// (`main/src/Services/ObjDet.cpp`).
//
//   g++ -O1 -ffp-contract=off object.cpp -o object && ./object
//
// `crop.bin`: the 120 x 120 RGB888 input of the model that `ObjDet::getFrame` makes of a
// 128 x 128 RGB565 picture. The picture is byte i = (i * 197 + 13) mod 256 of a counter.
//
// `rule.bin`: what `ObjDet::detect` returns for every pair of best and second-best raw
// score, one byte each for best = 0..255 (outer) and second = 0..best (inner): the number
// of classes, 0, 1 or 2.

#include <cstdint>
#include <cstdio>
#include <vector>

// The loop of `ObjDet::getFrame`, with the camera replaced by `srcBuffer`.
static void crop(const uint8_t* srcBuffer, uint8_t* dstBuffer){
	const int srcWidth = 128;
	const int srcHeight = 128;
	const int dstWidth = 120;
	const int dstHeight = 120;
	const int srcChannels = 2; // RGB565
	const int dstChannels = 3; // RGB888

	int startX = (srcWidth - dstWidth) / 2;
	int startY = (srcHeight - dstHeight) / 2;

	for (int y = 0; y < dstHeight; ++y) {
		for (int x = 0; x < dstWidth; ++x) {
			int srcIndex = ((startY + y) * srcWidth + (startX + x)) * srcChannels;
			int dstIndex = (y * dstWidth + x) * dstChannels;

			uint16_t pixel = (srcBuffer[srcIndex] << 8) | srcBuffer[srcIndex + 1];
			uint8_t r = (pixel >> 11) & 0x1F;
			uint8_t g = (pixel >> 5) & 0x3F;
			uint8_t b = pixel & 0x1F;

			dstBuffer[dstIndex] = (r << 3); // Convert 5-bit red to 8-bit
			dstBuffer[dstIndex + 1] = (g << 2); // Convert 6-bit green to 8-bit
			dstBuffer[dstIndex + 2] = (b << 3); // Convert 5-bit blue to 8-bit
		}
	}
}

// The decision of `ObjDet::detect` on the two best scores of `ObjDet::once`.
static uint8_t rule(uint8_t best, uint8_t second){
	const float scores[2] = { (float) best / 255.0f, (float) second / 255.0f };

	if(scores[0] >= 0.9){
		return 1;
	}else if(scores[1] >= 0.4){
		return 2;
	}

	return 0;
}

int main(){
	std::vector<uint8_t> picture(128 * 128 * 2);
	for(size_t i = 0; i < picture.size(); i++){
		picture[i] = (uint8_t) (i * 197 + 13);
	}

	std::vector<uint8_t> input(120 * 120 * 3);
	crop(picture.data(), input.data());

	FILE* file = fopen("crop.bin", "wb");
	fwrite(input.data(), 1, input.size(), file);
	fclose(file);

	file = fopen("rule.bin", "wb");
	for(int best = 0; best < 256; best++){
		for(int second = 0; second <= best; second++){
			fputc(rule((uint8_t) best, (uint8_t) second), file);
		}
	}
	fclose(file);

	return 0;
}
