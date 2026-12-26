package app.hz404.launcher;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;

import androidx.core.content.FileProvider;

import org.json.JSONException;

import java.io.File;
import java.io.IOException;
import java.net.SocketTimeoutException;
import java.net.UnknownHostException;
import java.security.NoSuchAlgorithmException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public final class LauncherActivity extends Activity {
    private static final int CORAL = 0xffff9576;
    private static final int INK = 0xfff5f0e8;
    private static final int BACKGROUND = 0xff171719;
    private static final String APK_TYPE = "application/vnd.android.package-archive";

    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private Button open;
    private Button install;
    private TextView status;
    private ProgressBar progress;
    private File downloaded;
    private String downloadedVersion;
    private boolean busy;
    private boolean awaitingPermission;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().setStatusBarColor(BACKGROUND);
        getWindow().setNavigationBarColor(BACKGROUND);
        ScrollView screen = new ScrollView(this);
        screen.setBackgroundColor(BACKGROUND);
        LinearLayout content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);
        content.setPadding(dp(24), dp(36), dp(24), dp(24));
        screen.addView(content, new ScrollView.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        TextView title = new TextView(this);
        title.setText("404 Hz");
        title.setTextSize(42);
        title.setTextColor(CORAL);
        title.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        content.addView(title);

        TextView subtitle = new TextView(this);
        subtitle.setText("Launcher para Android");
        subtitle.setTextSize(17);
        subtitle.setTextColor(INK);
        add(content, subtitle, 4);

        open = new Button(this);
        open.setText("Abrir 404 Hz");
        open.setOnClickListener(view -> {
            Intent app = getPackageManager().getLaunchIntentForPackage(AndroidRelease.APP_PACKAGE);
            if (app != null) startActivity(app);
        });
        add(content, open, 28);

        install = new Button(this);
        install.setBackgroundTintList(ColorStateList.valueOf(CORAL));
        install.setTextColor(Color.BLACK);
        install.setOnClickListener(view -> {
            if (downloaded == null) fetch();
            else requestInstall();
        });
        add(content, install, 8);

        progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progress.setMax(100);
        progress.setProgressTintList(ColorStateList.valueOf(CORAL));
        progress.setVisibility(View.GONE);
        add(content, progress, 16);

        status = new TextView(this);
        status.setTextColor(INK);
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        add(content, status, 10);
        setContentView(screen);
        updateButtons();
    }

    private void add(LinearLayout content, View view, int margin) {
        LinearLayout.LayoutParams layout = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        layout.topMargin = dp(margin);
        content.addView(view, layout);
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    @SuppressWarnings("deprecation")
    private PackageInfo installed() {
        try {
            return getPackageManager().getPackageInfo(AndroidRelease.APP_PACKAGE, 0);
        } catch (PackageManager.NameNotFoundException e) {
            return null;
        }
    }

    private void updateButtons() {
        PackageInfo current = installed();
        open.setVisibility(current == null ? View.GONE : View.VISIBLE);
        if (current != null && current.versionName.equals(downloadedVersion)) {
            downloaded = null;
            status.setText("404 Hz ya está instalado.");
        }
        install.setText(downloaded != null || current == null ? "Instalar 404 Hz" : "Buscar actualización");
        install.setEnabled(!busy);
    }

    private void fetch() {
        PackageInfo current = installed();
        busy = true;
        install.setEnabled(false);
        progress.setVisibility(View.VISIBLE);
        progress.setIndeterminate(true);
        status.setText("Buscando la versión de Android…");
        worker.execute(() -> {
            try {
                AndroidRelease release = AndroidRelease.latest();
                if (current != null && (release.version + "-mobile").equals(current.versionName)) {
                    onUi(() -> finishWork("Ya tienes 404 Hz " + release.version + "."));
                    return;
                }
                onUi(() -> {
                    progress.setIndeterminate(false);
                    progress.setProgress(0);
                    status.setText("Descargando 404 Hz " + release.version + "…");
                });
                File apk = release.download(new File(getCacheDir(), "install"),
                    getPackageManager(), percent -> onUi(() -> progress.setProgress(percent)));
                onUi(() -> {
                    downloaded = apk;
                    downloadedVersion = release.version + "-mobile";
                    finishWork("La APK está lista para instalar.");
                    requestInstall();
                });
            } catch (UnknownHostException | SocketTimeoutException e) {
                onUi(() -> finishWork("Conéctate a Internet para descargar 404 Hz e inténtalo de nuevo."));
            } catch (IOException e) {
                onUi(() -> finishWork(e.getMessage()));
            } catch (JSONException | NoSuchAlgorithmException e) {
                onUi(() -> finishWork("No se pudo verificar la versión de 404 Hz."));
            }
        });
    }

    private void onUi(Runnable work) {
        runOnUiThread(() -> {
            if (!isDestroyed()) work.run();
        });
    }

    private void finishWork(String message) {
        busy = false;
        progress.setVisibility(View.GONE);
        status.setText(message);
        updateButtons();
    }

    private void requestInstall() {
        if (downloaded == null || !downloaded.isFile()) {
            downloaded = null;
            finishWork("Vuelve a descargar la APK para instalarla.");
            return;
        }
        try {
            if (!getPackageManager().canRequestPackageInstalls()) {
                status.setText("En Ajustes, autoriza las instalaciones desde 404 Hz Launcher.");
                awaitingPermission = true;
                startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:" + getPackageName())));
                return;
            }
            Uri apk = FileProvider.getUriForFile(this, getPackageName() + ".install", downloaded);
            Intent prompt = new Intent(Intent.ACTION_VIEW);
            prompt.setDataAndType(apk, APK_TYPE);
            prompt.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            startActivity(prompt);
        } catch (ActivityNotFoundException | SecurityException e) {
            awaitingPermission = false;
            status.setText("Android no pudo abrir el instalador de paquetes.");
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        updateButtons();
        if (awaitingPermission) {
            awaitingPermission = false;
            if (getPackageManager().canRequestPackageInstalls()) requestInstall();
        }
    }

    @Override
    protected void onDestroy() {
        worker.shutdownNow();
        super.onDestroy();
    }
}
