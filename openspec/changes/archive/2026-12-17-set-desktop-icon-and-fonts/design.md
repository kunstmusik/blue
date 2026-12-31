## Context and decisions

The Java reference at `3ca3f40579c48a023299a68130d8ab6b9e950974` registers the 12 Roboto faces in `blue-plaf/src/main/java/blue/plaf/fonts/Fonts.java`. BSBLabel, BSBGroup and BSBKnob in `blue-core/src/main/java/blue/orchestra/blueSynthBuilder` use regular Roboto 12 by default. The Rust reader has the same default. The maintained application uses Fontsource Roboto. Use Java's unmodified TrueType faces for desktop text and preserve each host's own distribution notices.

Register the faces before showing a window. Keep the theme's rem baseline and monospace font separate from the proportional family. Retain the system font and report failure if registration fails. A platform can still shape text differently. Check actual face selection and glyph advances with the native backend.

Stage the existing Blue ICNS into the local app's Resources and declare it in Info.plist. Keep a single authoritative copy in the repository. Loose command-line binaries have no Finder bundle metadata. Other desktop packaging remains separate.

## Constitution and license review

No Java code is translated. Roboto 2.137 is Copyright 2011 Google Inc. All Rights Reserved. The supplied Apache-2.0 text matches the root license after newline normalization. Keep original bytes and bundle the license and attribution. The application icon is the repository's Blue artwork. The test uses the existing Apache-2.0 GPUI Apple backend. No new runtime dependency, persistence, history or engine ownership is introduced. Record remaining BSB geometry checks in the desktop capability and application zoom work.
