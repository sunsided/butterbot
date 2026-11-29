// Produces `steering.bin`: the motor speeds the C++ firmware derives from every joystick
// position, as pairs of signed bytes (left, right), for y = -100..100 (outer) and
// x = -100..100 (inner).
//
// The body of `speeds` is `RCState::onDriveData` of the C++ firmware, with the call to the
// base board replaced by the output. Build against the glm of that firmware
// (`components/CMF/lib/glm`):
//
//   g++ -O1 -ffp-contract=off -I <glm> steering.cpp -o steering && ./steering > steering.bin

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <glm/glm.hpp>
#include <glm/gtx/vector_angle.hpp>

static void speeds(int8_t joystickX, int8_t joystickY, int8_t& left, int8_t& right){
	if(joystickX == 0 && joystickY == 0){
		left = joystickX;
		right = joystickY;
		return;
	}

	static constexpr float MaxSpeed = 100.0f;

	glm::vec2 direction = { joystickX, joystickY };
	const float speed = glm::clamp(glm::length(direction), 0.0f, MaxSpeed);
	direction = glm::normalize(direction);

	float angle = glm::degrees(glm::angle(direction, { 0.0, 1.0 }));
	if(direction.x < 0){
		angle = 360.0f - angle;
	}

	static constexpr float circParts = 360.0f / 8.0f;

	float calcAngle = angle + circParts / 2.0f;
	if(calcAngle >= 360){
		calcAngle -= 360.0f;
	}

	const uint8_t number = std::floor(calcAngle / circParts);

	float leftSpeed = 0.0f;
	float rightSpeed = 0.0f;

	if(number == 0){
		leftSpeed = rightSpeed = 1.0f;
	}
	else if(number == 1){
		leftSpeed = 1.0f;
		rightSpeed = 0.2f;
	}
	else if(number == 2){
		leftSpeed = 1.0f;
		rightSpeed = -1.0f;
	}
	else if(number == 3){
		leftSpeed = -1.0f;
		rightSpeed = -0.2f;
	}
	else if(number == 4){
		leftSpeed = rightSpeed = -1.0f;
	}
	else if(number == 5){
		leftSpeed = -0.2f;
		rightSpeed = -1.0f;
	}
	else if(number == 6){
		leftSpeed = -1.0f;
		rightSpeed = 1.0f;
	}
	else if(number == 7){
		leftSpeed = 0.2f;
		rightSpeed = 1.0f;
	}

	leftSpeed = std::clamp(leftSpeed * speed * 2.0f, -100.0f, 100.0f);
	rightSpeed = std::clamp(rightSpeed * speed * 2.0f, -100.0f, 100.0f);

	left = leftSpeed;
	right = rightSpeed;
}

int main(){
	for(int y = -100; y <= 100; y++){
		for(int x = -100; x <= 100; x++){
			int8_t pair[2];
			speeds(x, y, pair[0], pair[1]);
			fwrite(pair, 1, 2, stdout);
		}
	}
}
