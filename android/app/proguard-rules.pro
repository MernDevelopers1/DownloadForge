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

# youtubedl-android unzips Python/yt-dlp/ffmpeg with Apache commons-compress, whose zip extra
# fields are created by reflection (ExtraFieldUtils), and reads yt-dlp's JSON with Jackson.
# Without these the release APK crashed at start (Phase 12 review, on the phone).
-keep class org.apache.commons.compress.** { *; }
-keep class com.fasterxml.jackson.** { *; }
-keepattributes Signature, *Annotation*, InnerClasses, EnclosingMethod
-dontwarn org.apache.commons.compress.**
-dontwarn com.fasterxml.jackson.**

