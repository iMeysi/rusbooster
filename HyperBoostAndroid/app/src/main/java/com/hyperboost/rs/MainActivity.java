package com.hyperboost.rs;

import android.annotation.SuppressLint;
import android.app.ActivityManager;
import android.app.NotificationManager;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.os.BatteryManager;
import android.os.Build;
import android.os.Bundle;
import android.os.PowerManager;
import android.provider.Settings;
import android.view.Display;
import android.view.View;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import androidx.appcompat.app.AppCompatActivity;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * HyperBoost RS Native Android Host Activity (100% Non-Root).
 * Bridges the embedded HTML/JS Gaming UI directly to official Non-Root Android APIs:
 *  - Installed Game Discovery & Direct Launching
 *  - Non-Root RAM Background Process Trimming with Whitelist
 *  - Non-Root Do Not Disturb (DND) Gaming Mode
 *  - Sustained Performance Mode & Preferred Display Refresh Rate
 *  - Real-Time Battery, RAM, Thermal Status & ARM64 NEON Rust Engine Verification
 */
public class MainActivity extends AppCompatActivity {

    private WebView webView;

    @SuppressLint({"SetJavaScriptEnabled"})
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        getWindow().setStatusBarColor(Color.parseColor("#080C16"));
        getWindow().setNavigationBarColor(Color.parseColor("#0A0F1C"));

        webView = new WebView(this);
        webView.setBackgroundColor(Color.parseColor("#080C16"));
        webView.setOverScrollMode(View.OVER_SCROLL_NEVER);

        WebSettings settings = webView.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setDatabaseEnabled(true);
        settings.setAllowFileAccess(true);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(true);
        settings.setMediaPlaybackRequiresUserGesture(false);

        webView.setWebViewClient(new WebViewClient());
        webView.setWebChromeClient(new WebChromeClient());

        // Register Non-Root AndroidBridge as window.AndroidBridge in JS
        webView.addJavascriptInterface(new AndroidBridge(this), "AndroidBridge");

        setContentView(webView);
        webView.loadUrl("file:///android_asset/index.html");
    }

    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        if (webView != null && webView.canGoBack()) {
            webView.goBack();
        } else {
            super.onBackPressed();
        }
    }

    /**
     * JavaScript <-> Non-Root Android Hardware & OS Bridge
     */
    public static class AndroidBridge {
        private final MainActivity activity;
        private final Context context;

        public AndroidBridge(MainActivity activity) {
            this.activity = activity;
            this.context = activity.getApplicationContext();
        }

        @JavascriptInterface
        public boolean launchGame(String packageId) {
            try {
                if (packageId == null || packageId.trim().isEmpty()) return false;
                PackageManager pm = context.getPackageManager();
                Intent launchIntent = pm.getLaunchIntentForPackage(packageId.trim());
                if (launchIntent != null) {
                    launchIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    context.startActivity(launchIntent);
                    return true;
                }
            } catch (Exception ignored) {
            }
            return false;
        }

        @JavascriptInterface
        public String applyNonRootGameBoost(
                String packageId,
                int targetHz,
                boolean enableDnd,
                boolean cleanRam,
                boolean sustainedPerf,
                String whitelistJson
        ) {
            JSONObject res = new JSONObject();
            try {
                int cleanedApps = 0;
                if (cleanRam) {
                    cleanedApps = cleanBackgroundRamWithWhitelist(whitelistJson);
                }
                boolean dndApplied = enableDnd && setGamingDnd(true);
                setSustainedPerformance(sustainedPerf);
                setPreferredRefreshRate(targetHz);
                boolean launched = launchGame(packageId);

                res.put("cleanedApps", cleanedApps);
                res.put("dndApplied", dndApplied);
                res.put("launched", launched);
                res.put("nonRoot", true);
                res.put("neonEngineBundled", hasBundledRustEngine());
            } catch (Exception ignored) {
            }
            return res.toString();
        }

        @JavascriptInterface
        public void setSustainedPerformance(final boolean enable) {
            activity.runOnUiThread(() -> {
                try {
                    PowerManager pm = (PowerManager) context.getSystemService(Context.POWER_SERVICE);
                    if (pm != null && pm.isSustainedPerformanceModeSupported()) {
                        activity.getWindow().setSustainedPerformanceMode(enable);
                    }
                } catch (Exception ignored) {
                }
            });
        }

        @JavascriptInterface
        public void setPreferredRefreshRate(final int targetHz) {
            activity.runOnUiThread(() -> {
                try {
                    WindowManager.LayoutParams lp = activity.getWindow().getAttributes();
                    lp.preferredRefreshRate = (float) targetHz;
                    activity.getWindow().setAttributes(lp);
                } catch (Exception ignored) {
                }
            });
        }

        @JavascriptInterface
        public boolean setGamingDnd(boolean enable) {
            try {
                NotificationManager nm = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
                if (nm == null || !nm.isNotificationPolicyAccessGranted()) {
                    return false;
                }
                nm.setInterruptionFilter(
                        enable
                                ? NotificationManager.INTERRUPTION_FILTER_PRIORITY
                                : NotificationManager.INTERRUPTION_FILTER_ALL
                );
                return true;
            } catch (Exception ignored) {
                return false;
            }
        }

        @JavascriptInterface
        public void openDndSettings() {
            try {
                Intent intent = new Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS);
                intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                context.startActivity(intent);
            } catch (Exception ignored) {
            }
        }

        @SuppressWarnings("deprecation")
        @JavascriptInterface
        public String getInstalledGames() {
            JSONArray games = new JSONArray();
            try {
                PackageManager pm = context.getPackageManager();
                List<ApplicationInfo> apps = pm.getInstalledApplications(PackageManager.GET_META_DATA);
                String myPkg = context.getPackageName();

                for (ApplicationInfo app : apps) {
                    if (app.packageName.equals(myPkg)) continue;
                    if (pm.getLaunchIntentForPackage(app.packageName) == null) continue;

                    boolean isGame = false;
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        isGame = (app.category == ApplicationInfo.CATEGORY_GAME);
                    }
                    if (!isGame && (app.flags & ApplicationInfo.FLAG_IS_GAME) != 0) {
                        isGame = true;
                    }

                    String pkgLower = app.packageName.toLowerCase();
                    if (!isGame && (
                            pkgLower.contains("pubg") ||
                            pkgLower.contains("tencent") ||
                            pkgLower.contains("callofduty") ||
                            pkgLower.contains("mihoyo") ||
                            pkgLower.contains("freefire") ||
                            pkgLower.contains("supercell") ||
                            pkgLower.contains("mobile.legends") ||
                            pkgLower.contains("minecraft") ||
                            pkgLower.contains("roblox") ||
                            pkgLower.contains("efootball") ||
                            pkgLower.contains("ea.gp.fifamobile")
                    )) {
                        isGame = true;
                    }

                    if (isGame) {
                        JSONObject item = new JSONObject();
                        CharSequence label = pm.getApplicationLabel(app);
                        item.put("name", label != null ? label.toString() : app.packageName);
                        item.put("packageId", app.packageName);
                        games.put(item);
                    }
                }
            } catch (Exception ignored) {
            }
            return games.toString();
        }

        @JavascriptInterface
        public int cleanBackgroundRam() {
            return cleanBackgroundRamWithWhitelist("[]");
        }

        @JavascriptInterface
        public int cleanBackgroundRamWithWhitelist(String whitelistJson) {
            int cleaned = 0;
            try {
                Set<String> whitelist = new HashSet<>();
                if (whitelistJson != null && !whitelistJson.trim().isEmpty()) {
                    JSONArray arr = new JSONArray(whitelistJson);
                    for (int i = 0; i < arr.length(); i++) {
                        whitelist.add(arr.optString(i, "").trim());
                    }
                }

                ActivityManager am = (ActivityManager) context.getSystemService(Context.ACTIVITY_SERVICE);
                PackageManager pm = context.getPackageManager();
                if (am == null || pm == null) return 0;

                String myPkg = context.getPackageName();
                List<ApplicationInfo> packages = pm.getInstalledApplications(0);
                for (ApplicationInfo app : packages) {
                    if ((app.flags & ApplicationInfo.FLAG_SYSTEM) != 0) continue;
                    if (app.packageName.equals(myPkg)) continue;
                    if (whitelist.contains(app.packageName)) continue;

                    am.killBackgroundProcesses(app.packageName);
                    cleaned++;
                }
            } catch (Exception ignored) {
            }
            return cleaned;
        }

        @SuppressWarnings("deprecation")
        @JavascriptInterface
        public String getDeviceTelemetry() {
            JSONObject obj = new JSONObject();
            try {
                ActivityManager am = (ActivityManager) context.getSystemService(Context.ACTIVITY_SERVICE);
                ActivityManager.MemoryInfo mi = new ActivityManager.MemoryInfo();
                if (am != null) {
                    am.getMemoryInfo(mi);
                    double usedPct = 100.0 * (1.0 - ((double) mi.availMem / Math.max(1.0, (double) mi.totalMem)));
                    obj.put("ramUsedPct", Math.round(usedPct * 10.0) / 10.0);
                    obj.put("ramAvailMb", mi.availMem / (1024L * 1024L));
                    obj.put("ramTotalMb", mi.totalMem / (1024L * 1024L));
                }

                IntentFilter filter = new IntentFilter(Intent.ACTION_BATTERY_CHANGED);
                Intent batteryStatus = context.registerReceiver(null, filter);
                if (batteryStatus != null) {
                    int level = batteryStatus.getIntExtra(BatteryManager.EXTRA_LEVEL, -1);
                    int scale = batteryStatus.getIntExtra(BatteryManager.EXTRA_SCALE, 100);
                    int tempTenths = batteryStatus.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 365);

                    int pct = (level >= 0 && scale > 0) ? (int) ((level * 100f) / scale) : 80;
                    double tempC = tempTenths / 10.0;

                    obj.put("batteryPct", pct);
                    obj.put("tempC", tempC);
                }

                WindowManager wm = (WindowManager) context.getSystemService(Context.WINDOW_SERVICE);
                if (wm != null) {
                    Display display = wm.getDefaultDisplay();
                    if (display != null) {
                        obj.put("refreshHz", Math.round(display.getRefreshRate()));
                    }
                }

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    PowerManager pm = (PowerManager) context.getSystemService(Context.POWER_SERVICE);
                    if (pm != null) {
                        obj.put("thermalStatus", pm.getCurrentThermalStatus());
                    }
                }

                obj.put("neonEngineBundled", hasBundledRustEngine());
            } catch (Exception ignored) {
            }
            return obj.toString();
        }

        private boolean hasBundledRustEngine() {
            try {
                String nativeLibDir = context.getApplicationInfo().nativeLibraryDir;
                File rustBin = new File(nativeLibDir, "libhyperboost_engine.so");
                return rustBin.exists();
            } catch (Exception ignored) {
                return false;
            }
        }
    }
}
