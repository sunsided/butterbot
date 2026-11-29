// Emits sizes, offsets and enumerator values of the controller protocol as seen by the
// compiler of the robot. Compile to assembly with the Xtensa compiler and read the
// constants from it:
//
//   xtensa-esp32s3-elf-g++ -std=gnu++23 -I. -S -o layout.s layout.cpp
//
// Needs the headers of components/ButterBot-Common of the C++ firmware (commit e3b8dd5) and
// a Log/Log.h that defines DEFINE_LOG and CMF_LOG as empty.
#include <cstddef>
#include "BBData.h"
#include "Scenarios.h"
#define V(name, value) extern const unsigned name; const unsigned name = (unsigned)(value);
V(bb_size, sizeof(BB))
V(bb_state_offset, offsetof(BB, state))
V(bb_action_offset, offsetof(BB, action))
V(bb_data_size_offset, offsetof(BB, dataSize))
V(bb_data_size_size, sizeof(BB::dataSize))
V(bb_state_size, sizeof(BB::State))
V(bb_action_size, sizeof(BB::Action))
V(state_rc, BB::State::RC)
V(idle_settings_sync, BB::Action::Idle::SettingsSync)
V(scenario_settings_activity, BB::Action::Scenario::SettingsActivity)
V(rc_feed_status, BB::Action::RC::FeedStatus)
V(ctrl_size, sizeof(Ctrl))
V(command_size, sizeof(Ctrl::Command))
V(command_settings, Ctrl::Settings)
V(drive_size, sizeof(DriveData))
V(drive_x_offset, offsetof(DriveData, joystickX))
V(drive_y_offset, offsetof(DriveData, joystickY))
V(settings_size, sizeof(SettingsData))
V(settings_front_offset, offsetof(SettingsData, frontSensor))
V(settings_bottom_offset, offsetof(SettingsData, bottomSensor))
V(settings_activity_offset, offsetof(SettingsData, activityMode))
V(rc_size, sizeof(RCData))
V(rc_ssid_offset, offsetof(RCData, SSID))
V(rc_password_offset, offsetof(RCData, password))
V(scenario_size, sizeof(BB::Action::Scenario))
V(scenario_data_size, sizeof(ScenarioData))
V(settings_sync_size, sizeof(SettingsSyncData))
V(battery_level_size, sizeof(BatteryLevelData))
V(listen_data_size, sizeof(ListenData))
