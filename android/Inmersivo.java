package com.akaomi.femheaven;

import android.app.Activity;
import android.os.Build;
import android.view.DisplayCutout;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;

/**
 * Pantalla completa inmersiva: oculta las barras del sistema y publica en
 * {@link #corte} el alto del corte de cámara en dp (-1 mientras no se sabe).
 * Todo lo que toca la ventana corre en el hilo de interfaz de Android.
 */
public final class Inmersivo {
    public static volatile float corte = -1f;

    public static void aplicar(final Activity act) {
        act.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Window w = act.getWindow();
                    if (Build.VERSION.SDK_INT >= 30) {
                        w.setDecorFitsSystemWindows(false);
                        w.setStatusBarColor(0);
                        w.setNavigationBarColor(0);
                        WindowManager.LayoutParams lp = w.getAttributes();
                        lp.layoutInDisplayCutoutMode =
                                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS;
                        w.setAttributes(lp);
                        WindowInsetsController c = w.getInsetsController();
                        if (c != null) {
                            c.setSystemBarsBehavior(
                                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                            c.hide(WindowInsets.Type.systemBars());
                        }
                    } else {
                        w.addFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN);
                        WindowManager.LayoutParams lp = w.getAttributes();
                        lp.layoutInDisplayCutoutMode =
                                WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
                        w.setAttributes(lp);
                        View decor = w.getDecorView();
                        decor.setSystemUiVisibility(
                                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                                        | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                                        | View.SYSTEM_UI_FLAG_FULLSCREEN);
                    }
                    float dp = 0f;
                    View decor = w.getDecorView();
                    WindowInsets root = decor.getRootWindowInsets();
                    if (root != null) {
                        DisplayCutout cut = root.getDisplayCutout();
                        if (cut != null) {
                            float dens = act.getResources().getDisplayMetrics().density;
                            if (dens > 0f) {
                                dp = cut.getSafeInsetTop() / dens;
                            }
                        }
                    }
                    corte = dp;
                } catch (Throwable t) {
                    corte = 0f;
                }
            }
        });
    }
}
