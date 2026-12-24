# Keep HyperBoost RS JavaScript bridge methods
-keepclassmembers class com.hyperboost.rs.MainActivity$AndroidBridge {
    @android.webkit.JavascriptInterface <methods>;
}
