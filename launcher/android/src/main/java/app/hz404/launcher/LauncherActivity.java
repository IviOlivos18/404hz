package app.hz404.launcher;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.EditText;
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
    private int coral;
    private int ink;
    private int dim;
    private int well;
    private int line;
    private int bg;
    private static final String APK_TYPE = "application/vnd.android.package-archive";

    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private Button open;
    private Button install;
    private TextView status;
    private TextView emptySearch;
    private LinearLayout card;
    private ProgressBar progress;
    private File downloaded;
    private String downloadedVersion;
    private boolean busy;
    private boolean awaitingPermission;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
            == Configuration.UI_MODE_NIGHT_YES;
        bg = dark ? 0xff171719 : 0xfff6f4ef;
        well = dark ? 0xff0f0f11 : 0xffffffff;
        line = dark ? 0xff3c3c41 : 0xffd4d0c8;
        ink = dark ? 0xfff5f0e8 : 0xff18181b;
        dim = dark ? 0xffa4a09c : 0xff6e6a64;
        coral = dark ? 0xffff9576 : 0xffe86f4c;

        getWindow().setStatusBarColor(bg);
        getWindow().setNavigationBarColor(bg);
        ScrollView screen = new ScrollView(this);
        screen.setBackgroundColor(bg);
        LinearLayout content = new LinearLayout(this);
        content.setOrientation(LinearLayout.VERTICAL);
        content.setPadding(dp(22), dp(32), dp(22), dp(24));
        screen.addView(content, new ScrollView.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Header: helloscript + Android badge
        LinearLayout header = new LinearLayout(this);
        header.setOrientation(LinearLayout.HORIZONTAL);
        header.setGravity(Gravity.CENTER_VERTICAL);
        content.addView(header);

        TextView brand = new TextView(this);
        brand.setText("helloscript");
        brand.setTextSize(24);
        brand.setTextColor(ink);
        brand.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        header.addView(brand);

        TextView badge = new TextView(this);
        badge.setText("Android");
        badge.setTextSize(12);
        badge.setTextColor(dim);
        badge.setTypeface(Typeface.MONOSPACE);
        badge.setPadding(dp(10), dp(4), dp(10), dp(4));
        badge.setBackground(box(well, line, 12));
        LinearLayout.LayoutParams badgeLp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        badgeLp.leftMargin = dp(12);
        header.addView(badge, badgeLp);

        // Search bar on the first screen
        EditText search = new EditText(this);
        search.setHint("Buscar aplicación…");
        search.setHintTextColor(dim);
        search.setTextColor(ink);
        search.setTextSize(14);
        search.setTypeface(Typeface.MONOSPACE);
        search.setSingleLine(true);
        search.setPadding(dp(14), dp(12), dp(14), dp(12));
        search.setBackground(box(well, line, 12));
        add(content, search, 16);

        emptySearch = new TextView(this);
        emptySearch.setText("No se encontraron aplicaciones.");
        emptySearch.setTextColor(dim);
        emptySearch.setTextSize(13);
        emptySearch.setTypeface(Typeface.MONOSPACE);
        emptySearch.setGravity(Gravity.CENTER);
        emptySearch.setVisibility(View.GONE);
        add(content, emptySearch, 24);

        // App Card
        card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(dp(18), dp(18), dp(18), dp(18));
        card.setBackground(box(well, line, 14));
        add(content, card, 22);

        LinearLayout cardTop = new LinearLayout(this);
        cardTop.setOrientation(LinearLayout.HORIZONTAL);
        cardTop.setGravity(Gravity.CENTER_VERTICAL);
        card.addView(cardTop);

        TextView iconBadge = new TextView(this);
        iconBadge.setText("404");
        iconBadge.setTextSize(18);
        iconBadge.setTextColor(0xff0f0f11);
        iconBadge.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        iconBadge.setGravity(Gravity.CENTER);
        iconBadge.setBackground(box(coral, coral, 12));
        cardTop.addView(iconBadge, new LinearLayout.LayoutParams(dp(56), dp(56)));

        LinearLayout titleCol = new LinearLayout(this);
        titleCol.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams titleColLp = new LinearLayout.LayoutParams(
            0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        titleColLp.leftMargin = dp(14);
        cardTop.addView(titleCol, titleColLp);

        TextView title = new TextView(this);
        title.setText("404 Hz");
        title.setTextSize(20);
        title.setTextColor(ink);
        title.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        titleCol.addView(title);

        TextView subtitle = new TextView(this);
        subtitle.setText("Tu cabina de DJ");
        subtitle.setTextSize(13);
        subtitle.setTextColor(dim);
        subtitle.setTypeface(Typeface.MONOSPACE);
        titleCol.addView(subtitle);

        open = new Button(this);
        open.setText("Abrir 404 Hz");
        open.setAllCaps(false);
        open.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        open.setTextColor(ink);
        open.setBackground(box(bg, line, 10));
        open.setOnClickListener(view -> {
            Intent app = getPackageManager().getLaunchIntentForPackage(AndroidRelease.APP_PACKAGE);
            if (app != null) startActivity(app);
        });
        add(card, open, 18);

        install = new Button(this);
        install.setAllCaps(false);
        install.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        install.setBackground(box(coral, coral, 10));
        install.setTextColor(0xff0f0f11);
        install.setOnClickListener(view -> {
            if (downloaded == null) fetch();
            else requestInstall();
        });
        add(card, install, 10);

        progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progress.setMax(100);
        progress.setProgressTintList(ColorStateList.valueOf(coral));
        progress.setVisibility(View.GONE);
        add(card, progress, 16);

        status = new TextView(this);
        status.setTextColor(dim);
        status.setTextSize(13);
        status.setTypeface(Typeface.MONOSPACE);
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        add(card, status, 12);

        search.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) {
                String q = s.toString().trim().toLowerCase();
                boolean match = q.isEmpty() || "404 hz".contains(q) || "tu cabina de dj".contains(q);
                card.setVisibility(match ? View.VISIBLE : View.GONE);
                emptySearch.setVisibility(match ? View.GONE : View.VISIBLE);
            }
            @Override public void afterTextChanged(Editable s) {}
        });

        setContentView(screen);
        updateButtons();
    }

    private GradientDrawable box(int fill, int stroke, int radiusDp) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fill);
        d.setStroke(dp(1), stroke);
        d.setCornerRadius(dp(radiusDp));
        return d;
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
