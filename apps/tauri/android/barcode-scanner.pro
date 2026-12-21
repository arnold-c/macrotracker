# R8 rules for the native barcode scanner (docs/tauri-app.md). `just`
# copies this into gen/android/app/, whose build.gradle.kts applies every
# *.pro file there to release builds.
#
# ML Kit, used by tauri-plugin-barcode-scanner, creates its
# ComponentRegistrar classes by reflection through their no-arg
# constructors. firebase-components' own rule keeps only the class
# names, so R8 removes the constructors, ML Kit never registers its
# components, and the first camera frame crashes the app with a
# NullPointerException in InputImage.fromMediaImage. Debug builds are
# not minified, so only release builds crash.
-keep class * implements com.google.firebase.components.ComponentRegistrar { public <init>(); }
