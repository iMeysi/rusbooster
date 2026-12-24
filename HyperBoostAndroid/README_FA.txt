======================================================================
  HyperBoost RS — Non-Root Android Game Booster + ARM64 NEON FrameGen
======================================================================

دو روش سریع برای دریافت فایل نصبی HyperBoostRS.apk:

روش 1 (سریع‌ترین و رایگان — بدون نیاز به Android Studio):
  1. یک ریپازیتوری (Repository) جدید در سایت github.com بسازید.
  2. تمام فایل‌ها و پوشه‌های داخل پوشه HyperBoostAndroid (از جمله پوشه .github)
     را در آن ریپازیتوری آپلود کنید.
  3. در GitHub وارد تب Actions شوید؛ ورک‌فلو «Build HyperBoost RS APK» به‌صورت
     خودکار موتور Rust را با ARM64 NEON کامپایل کرده و فایل APK را می‌سازد.
  4. پس از ~2 دقیقه، فایل «HyperBoostRS-APK» را دانلود و app-debug.apk را
     روی گوشی اندرویدی (بدون نیاز به روت) نصب کنید!

روش 2 (با Android Studio در ویندوز):
  1. در Android Studio گزینه Open را بزنید و پوشه HyperBoostAndroid را باز کنید.
  2. از منوی بالا مسیر زیر را بزنید:
     Build -> Build Bundle(s) / APK(s) -> Build APK(s)
  3. فایل APK در مسیر app/build/outputs/apk/debug/app-debug.apk آماده می‌شود.
