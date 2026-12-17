# The engine is Rust. Every function in app.tinyasr.dictate.Native is declared external here and
# looked up by name from the native side, so R8 must not rename or remove them: a renamed method
# is a link error at runtime, not at build time, and the first thing a user would hear is that
# dictation never starts.
-keepclasseswithmembernames,includedescriptorclasses class app.tinyasr.dictate.Native {
    native <methods>;
}
-keep class app.tinyasr.dictate.Native { *; }

# The activity is started by name from the launcher intent.
-keep class app.tinyasr.dictate.MainActivity { *; }
