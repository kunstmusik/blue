# Configure the two generated public SDK headers from Csound's release templates.
set(CS_VERSION 7)
set(CS_SUBVER 0)
set(CS_PATCHLEVEL 0)
set(CS_PACKAGE_DATE_DEFINE "\"2026-10-21\"")
set(USE_DOUBLE ON)

configure_file("${CSOUND_HEADERS}/version.h.in" "${CSOUND_HEADERS}/version.h")
configure_file("${CSOUND_HEADERS}/float-version.h.in" "${CSOUND_HEADERS}/float-version.h")
