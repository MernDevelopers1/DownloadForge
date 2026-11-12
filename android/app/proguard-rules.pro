# Keep rules for Mozilla UniFFI and JNA
-keep class uniffi.** { *; }
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.Structure {
    <fields>;
}
-dontwarn java.awt.**

# Keep rules for youtubedl-android, FFmpeg and WorkManager
-keep class com.yausername.** { *; }
-keep class io.github.junkfood02.** { *; }
-keep class androidx.work.** { *; }
-keep class com.downloadforge.app.** { *; }

