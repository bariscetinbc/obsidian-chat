package org.obsidianchat.app;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.graphics.PixelFormat;
import android.os.IBinder;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.webkit.CookieManager;
import android.webkit.PermissionRequest;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.util.HashMap;

public final class OnyxWebViewHost {
    private static final int NAV_BACK = 0;
    private static final int NAV_FORWARD = 1;
    private static final int NAV_RELOAD = 2;
    private static final int NAV_LOAD_URL = 3;
    private static final int NAV_CLOSE = 4;

    private static final String DESKTOP_CHROME_UA =
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.6943.137 Safari/537.36";
    private static final String MOBILE_CHROME_UA =
        "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.6943.137 Mobile Safari/537.36";

    private static final HashMap<Long, WebView> WEB_VIEWS = new HashMap<Long, WebView>();
    private static final HashMap<Long, String> INITIAL_URLS = new HashMap<Long, String>();
    private static OnyxWebContainer container;
    private static boolean containerAttached = false;
    private static long activeAccountId = -1L;
    private static long syncGeneration = 0L;

    private OnyxWebViewHost() {
    }

    private static final class OnyxWebContainer extends FrameLayout {
        OnyxWebContainer(Activity activity) {
            super(activity);
            setBackgroundColor(0xFF0A0C0F);
        }

        @Override
        public boolean dispatchKeyEvent(KeyEvent event) {
            if (event != null
                && event.getKeyCode() == KeyEvent.KEYCODE_BACK
                && event.getAction() == KeyEvent.ACTION_UP) {
                WebView active = WEB_VIEWS.get(activeAccountId);
                if (active != null && active.canGoBack()) {
                    active.goBack();
                    return true;
                }
            }
            return super.dispatchKeyEvent(event);
        }
    }

    private static String chooseUserAgent(String url) {
        if (url != null) {
            String lower = url.toLowerCase();
            if (lower.contains("web.telegram.org") || lower.contains("instagram.com")) {
                return MOBILE_CHROME_UA;
            }
        }
        return DESKTOP_CHROME_UA;
    }

    private static boolean isBlockedAppScheme(String lowerUrl) {
        return lowerUrl.startsWith("market://")
            || lowerUrl.startsWith("msteams://")
            || lowerUrl.startsWith("fb-messenger://")
            || lowerUrl.startsWith("fb://")
            || lowerUrl.startsWith("discord://")
            || lowerUrl.startsWith("slack://")
            || lowerUrl.startsWith("tg://")
            || lowerUrl.startsWith("instagram://");
    }

    private static WebView createWebView(Activity activity, String initialUrl) {
        WebView wv = new WebView(activity);
        wv.setBackgroundColor(0xFF0A0C0F);
        wv.setFocusable(true);
        wv.setFocusableInTouchMode(true);

        WebSettings ws = wv.getSettings();
        if (ws != null) {
            ws.setJavaScriptEnabled(true);
            ws.setDomStorageEnabled(true);
            ws.setDatabaseEnabled(true);
            ws.setJavaScriptCanOpenWindowsAutomatically(true);
            ws.setSupportMultipleWindows(false);
            ws.setMediaPlaybackRequiresUserGesture(false);
            ws.setLoadWithOverviewMode(true);
            ws.setUseWideViewPort(true);
            ws.setSupportZoom(true);
            ws.setBuiltInZoomControls(true);
            ws.setDisplayZoomControls(false);
            ws.setMixedContentMode(WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE);
            ws.setUserAgentString(chooseUserAgent(initialUrl));
        }

        CookieManager cm = CookieManager.getInstance();
        if (cm != null) {
            cm.setAcceptCookie(true);
            cm.setAcceptThirdPartyCookies(wv, true);
        }

        wv.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                if (request == null || request.getUrl() == null) {
                    return false;
                }
                String u = request.getUrl().toString();
                String lower = u.toLowerCase();
                if (lower.startsWith("http://")
                    || lower.startsWith("https://")
                    || lower.startsWith("about:")
                    || lower.startsWith("blob:")
                    || lower.startsWith("data:")) {
                    return false;
                }
                if (lower.startsWith("intent://")) {
                    try {
                        Intent parsed = Intent.parseUri(u, Intent.URI_INTENT_SCHEME);
                        String fallback = parsed.getStringExtra("browser_fallback_url");
                        if (fallback != null) {
                            String fbLower = fallback.toLowerCase();
                            if (fbLower.startsWith("http://") || fbLower.startsWith("https://")) {
                                view.loadUrl(fallback);
                            }
                        }
                    } catch (Throwable ignored) {
                    }
                    return true;
                }
                if (isBlockedAppScheme(lower)) {
                    return true;
                }
                return true;
            }
        });

        wv.setWebChromeClient(new WebChromeClient() {
            @Override
            public void onPermissionRequest(PermissionRequest request) {
                if (request == null) {
                    return;
                }
                try {
                    request.grant(request.getResources());
                } catch (Throwable ignored) {
                }
            }
        });

        if (initialUrl != null && !initialUrl.isEmpty()) {
            wv.loadUrl(initialUrl);
        }
        return wv;
    }

    public static void sync(
        final Activity activity,
        final long accountId,
        final String url,
        final int x,
        final int y,
        final int w,
        final int h
    ) {
        if (activity == null || activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        final long gen = ++syncGeneration;
        syncWithGen(activity, accountId, url, x, y, w, h, gen);
    }

    private static void syncWithGen(
        final Activity activity,
        final long accountId,
        final String url,
        final int x,
        final int y,
        final int w,
        final int h,
        final long expectedGen
    ) {
        if (activity == null
            || activity.isFinishing()
            || activity.isDestroyed()
            || expectedGen != syncGeneration) {
            return;
        }
        final View decor = activity.getWindow() != null ? activity.getWindow().getDecorView() : null;
        if (decor == null) {
            return;
        }
        IBinder token = decor.getWindowToken();
        if (token == null) {
            decor.post(new Runnable() {
                @Override
                public void run() {
                    syncWithGen(activity, accountId, url, x, y, w, h, expectedGen);
                }
            });
            return;
        }

        if (container != null && container.getContext() != activity) {
            container.removeAllViews();
            container = null;
            containerAttached = false;
        }
        if (container == null) {
            container = new OnyxWebContainer(activity);
        }

        WebView wv = WEB_VIEWS.get(accountId);
        if (wv == null) {
            wv = createWebView(activity, url);
            WEB_VIEWS.put(accountId, wv);
            INITIAL_URLS.put(accountId, url != null ? url : "");
        } else if (url != null && !url.isEmpty()) {
            String prevUrl = INITIAL_URLS.get(accountId);
            if (prevUrl == null || !prevUrl.equals(url)) {
                INITIAL_URLS.put(accountId, url);
                wv.loadUrl(url);
            }
        }

        if (activeAccountId != accountId || wv.getParent() != container) {
            container.removeAllViews();
            ViewGroup parent = (ViewGroup) wv.getParent();
            if (parent != null) {
                parent.removeView(wv);
            }
            container.addView(
                wv,
                new FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT
                )
            );
            activeAccountId = accountId;
        }

        WindowManager.LayoutParams lp = new WindowManager.LayoutParams(
            Math.max(1, w),
            Math.max(1, h),
            Math.max(0, x),
            Math.max(0, y),
            WindowManager.LayoutParams.TYPE_APPLICATION_PANEL,
            WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL
                | WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN
                | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS
                | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED,
            PixelFormat.OPAQUE
        );
        lp.gravity = Gravity.TOP | Gravity.START;
        lp.token = token;
        lp.softInputMode = WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE;

        WindowManager wm = activity.getWindowManager();
        if (wm == null) {
            return;
        }
        try {
            if (!containerAttached) {
                wm.addView(container, lp);
                containerAttached = true;
            } else {
                wm.updateViewLayout(container, lp);
            }
        } catch (Throwable ignored) {
        }
    }

    public static void hideAll(Activity activity) {
        syncGeneration += 1L;
        if (container != null && containerAttached && activity != null) {
            try {
                InputMethodManager imm =
                    (InputMethodManager) activity.getSystemService(Context.INPUT_METHOD_SERVICE);
                if (imm != null && container.getWindowToken() != null) {
                    imm.hideSoftInputFromWindow(container.getWindowToken(), 0);
                }
            } catch (Throwable ignored) {
            }
            WindowManager wm = activity.getWindowManager();
            if (wm != null) {
                try {
                    wm.removeViewImmediate(container);
                } catch (Throwable ignored) {
                }
            }
        }
        containerAttached = false;
        activeAccountId = -1L;
        try {
            CookieManager cm = CookieManager.getInstance();
            if (cm != null) {
                cm.flush();
            }
        } catch (Throwable ignored) {
        }
    }

    public static void navigate(Activity activity, long accountId, int action, String url) {
        WebView wv = WEB_VIEWS.get(accountId);
        if (action == NAV_CLOSE) {
            if (activeAccountId == accountId) {
                hideAll(activity);
            }
            INITIAL_URLS.remove(accountId);
            if (wv != null) {
                WEB_VIEWS.remove(accountId);
                try {
                    ViewGroup parent = (ViewGroup) wv.getParent();
                    if (parent != null) {
                        parent.removeView(wv);
                    }
                    wv.stopLoading();
                    wv.destroy();
                } catch (Throwable ignored) {
                }
            }
            return;
        }
        if (wv == null) {
            return;
        }
        switch (action) {
            case NAV_BACK:
                if (wv.canGoBack()) {
                    wv.goBack();
                }
                break;
            case NAV_FORWARD:
                if (wv.canGoForward()) {
                    wv.goForward();
                }
                break;
            case NAV_RELOAD:
                wv.reload();
                break;
            case NAV_LOAD_URL:
                if (url != null && !url.isEmpty()) {
                    wv.loadUrl(url);
                }
                break;
            default:
                break;
        }
    }

    public static void closeAll(Activity activity) {
        hideAll(activity);
        for (WebView wv : WEB_VIEWS.values()) {
            try {
                ViewGroup parent = (ViewGroup) wv.getParent();
                if (parent != null) {
                    parent.removeView(wv);
                }
                wv.stopLoading();
                wv.destroy();
            } catch (Throwable ignored) {
            }
        }
        WEB_VIEWS.clear();
        INITIAL_URLS.clear();
        container = null;
    }
}
