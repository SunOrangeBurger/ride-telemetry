# JNA finds its classes and the UniFFI interfaces by reflection.
-dontwarn java.awt.**
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keepclassmembers class dev.ridetelemetry.ffi.**, dev.ridetelemetry.store.**, dev.ridetelemetry.telemetry.** { native <methods>; }
