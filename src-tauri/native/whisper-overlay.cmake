# whisper-rs-sys 0.15.0 includes this file while configuring its private copy
# of whisper.cpp. The upstream file calls project() twice.
if(_marswind_whisper_overlay_checked)
    return()
endif()
set(_marswind_whisper_overlay_checked TRUE)

set(patch_files
    "${CMAKE_CURRENT_LIST_DIR}/reuse-auto-encoder.patch"
    "${CMAKE_CURRENT_LIST_DIR}/reuse-vad-prefix.patch")
foreach(dependency IN ITEMS "${CMAKE_CURRENT_LIST_FILE}" ${patch_files})
    execute_process(COMMAND "${CMAKE_COMMAND}" -E echo "cargo:rerun-if-changed=${dependency}")
endforeach()

set(source_file "${CMAKE_CURRENT_SOURCE_DIR}/src/whisper.cpp")
set(upstream_hash d1e041704c12e20b8eb9596632db3b3b31046348dbb0e493f8a5ab8edd5f4376)
set(patched_hash fa1ab74e15d31ea4365b860edb95785b2b8636a6a7c0d6055d924ee25ef53310)
file(SHA256 "${source_file}" source_hash)
if(source_hash STREQUAL patched_hash)
    return()
endif()

# Keep the original in the build directory so an edited patch can be reapplied
# without modifying Cargo's registry or requiring a clean build.
set(original_file "${CMAKE_CURRENT_BINARY_DIR}/marswind-whisper.cpp.original")
if(source_hash STREQUAL upstream_hash)
    configure_file("${source_file}" "${original_file}" COPYONLY)
endif()
if(NOT EXISTS "${original_file}")
    message(FATAL_ERROR "Unsupported whisper.cpp source for the Marswind patch: ${source_hash}")
endif()
file(SHA256 "${original_file}" original_hash)
if(NOT original_hash STREQUAL upstream_hash)
    message(FATAL_ERROR "Saved whisper.cpp source fails verification: ${original_hash}")
endif()

find_program(patch_command patch)
if(NOT patch_command)
    message(FATAL_ERROR "Marswind needs the patch command to build whisper.cpp")
endif()
set(overlay "${CMAKE_CURRENT_BINARY_DIR}/marswind-whisper-overlay")
set(candidate "${overlay}/src/whisper.cpp")
configure_file("${original_file}" "${candidate}" COPYONLY)
foreach(patch_file IN LISTS patch_files)
    execute_process(
        COMMAND "${patch_command}" -p1 --batch -i "${patch_file}"
        WORKING_DIRECTORY "${overlay}"
        RESULT_VARIABLE patch_status
    )
    if(NOT patch_status STREQUAL "0")
        message(FATAL_ERROR "Could not apply ${patch_file}")
    endif()
endforeach()
file(SHA256 "${candidate}" candidate_hash)
if(NOT candidate_hash STREQUAL patched_hash)
    message(FATAL_ERROR "Patched whisper.cpp source fails verification: ${candidate_hash}")
endif()
configure_file("${candidate}" "${source_file}" COPYONLY)
