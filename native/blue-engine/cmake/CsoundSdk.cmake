# find_path trusts cached directories even after an SDK move or upgrade.
if(BLUE_CSOUND_INCLUDE_DIR AND
   (NOT EXISTS "${BLUE_CSOUND_INCLUDE_DIR}/csdl.h" OR
    NOT EXISTS "${BLUE_CSOUND_INCLUDE_DIR}/version.h"))
    unset(BLUE_CSOUND_INCLUDE_DIR CACHE)
endif()
find_path(BLUE_CSOUND_INCLUDE_DIR csdl.h
    HINTS /Library/Frameworks/CsoundLib64.framework/Headers
          /Applications/Csound/CsoundLib64.framework/Headers
          /Applications/Csound/CsoundLib64.framework/Versions/Current/Headers
    PATH_SUFFIXES csound csound64)
if(BLUE_CSOUND_INCLUDE_DIR AND EXISTS "${BLUE_CSOUND_INCLUDE_DIR}/version.h")
    file(STRINGS "${BLUE_CSOUND_INCLUDE_DIR}/version.h" blue_csound_major
         REGEX "^#define CS_VERSION +\\(7\\)")
endif()
if(BLUE_REQUIRE_CSOUND_SDK AND NOT blue_csound_major)
    message(FATAL_ERROR
        "Desktop playback requires the Csound 7 plugin SDK. "
        "Set CMAKE_INCLUDE_PATH to the directory containing csdl.h and version.h "
        "or configure BLUE_CSOUND_INCLUDE_DIR explicitly.")
endif()
