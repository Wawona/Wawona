cmake_minimum_required(VERSION 3.27)
project(wawona_asteroid_native_frame_probe LANGUAGES CXX)
find_package(Qt6 6.10 REQUIRED COMPONENTS Gui Quick Network WebSockets)
set(CMAKE_AUTOMOC ON)
add_library(wawona-asteroid-frame-provider STATIC WawonaFrameView.cpp WawonaFrameView.hpp)
target_compile_features(wawona-asteroid-frame-provider PUBLIC cxx_std_17)
target_link_libraries(wawona-asteroid-frame-provider PUBLIC Qt6::Gui Qt6::Quick Qt6::Network Qt6::WebSockets)
add_executable(wawona-asteroid-native-frame-probe native-frame-probe.cpp)
target_link_libraries(wawona-asteroid-native-frame-probe PRIVATE wawona-asteroid-frame-provider)

# The app extension supplies its native factory to the unchanged reusable
# Exact reference runner. The real product Contract is supplied separately.
if(EXACT_ASTEROID_REFERENCE_DIR)
    find_package(Qt6 6.10 REQUIRED COMPONENTS Qml Test)
    set(pair "${EXACT_ASTEROID_REFERENCE_DIR}")
    get_filename_component(qt_root "${pair}/../.." ABSOLUTE)
    add_executable(wawona-asteroid-native-product-probe
        native-product-mount.cpp "${pair}/main.cpp")
    target_compile_features(wawona-asteroid-native-product-probe PRIVATE cxx_std_17)
    target_compile_definitions(wawona-asteroid-native-product-probe PRIVATE EXACT_NATIVE_PAIR_EMBEDDED)
    target_link_libraries(wawona-asteroid-native-product-probe PRIVATE
        wawona-asteroid-frame-provider Qt6::Qml Qt6::Test)
    qt_add_resources(wawona-asteroid-native-product-probe "pair" PREFIX "/" BASE "${qt_root}"
        FILES "${pair}/ExactNativePair.qml" "${pair}/ExactReferenceGrid.qml"
        "${qt_root}/pairs/ExactReferenceList.qml"
        "${qt_root}/ExactActionRow.qml" "${qt_root}/ExactCommandRow.qml" "${qt_root}/ExactSwitchRow.qml")
endif()
