package app.hz404.mobile;

import android.Manifest;
import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.text.InputType;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.view.inputmethod.InputMethodManager;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;

import com.journeyapps.barcodescanner.ScanIntentResult;
import com.journeyapps.barcodescanner.ScanOptions;

import java.io.ByteArrayInputStream;
import java.util.Collections;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public final class DesktopRemoteActivity extends Activity {
    private static final Pattern PAIRING = Pattern.compile(
        "http://((?:[0-9]{1,3}\\.){3}[0-9]{1,3}):([1-9][0-9]{0,4})/\\?k=(?:[A-Za-z0-9_-]{16}|[0-9a-f]{24})");
    private static final int REQUEST_CAMERA = 1;
    private static final int SCAN_DESKTOP = 2;
    private static boolean webViewConfigured;

    private WebView remote;
    private String manualAddress = "";

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (Build.VERSION.SDK_INT >= 28 && !webViewConfigured) {
            WebView.setDataDirectorySuffix("desktop");
            webViewConfigured = true;
        }
        showPairing("", null);
    }

    static Uri pairingAddress(String text) {
        Matcher link = PAIRING.matcher(text);
        if (!link.matches() || Integer.parseInt(link.group(2)) > 65535) {
            return null;
        }
        String[] octets = link.group(1).split("\\.");
        for (String octet : octets) {
            if (Integer.parseInt(octet) > 255 || (octet.length() > 1 && octet.startsWith("0"))) {
                return null;
            }
        }
        int first = Integer.parseInt(octets[0]);
        int second = Integer.parseInt(octets[1]);
        boolean local = first == 10 || (first == 172 && second >= 16 && second <= 31)
            || (first == 192 && second == 168) || (first == 169 && second == 254);
        return local ? Uri.parse(text) : null;
    }

    private void showPairing(String address, String message) {
        closeRemote();
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        int pad = Math.round(16 * getResources().getDisplayMetrics().density);
        layout.setPadding(pad, pad, pad, pad);

        TextView title = new TextView(this);
        title.setText("Conectar al escritorio");
        title.setTextSize(22);
        layout.addView(title);

        TextView help = new TextView(this);
        help.setText("Conecta ambos dispositivos a la misma red local y abre Teléfono en 404 Hz del escritorio.");
        help.setPadding(0, pad, 0, pad);
        layout.addView(help);

        EditText link = new EditText(this);
        link.setSingleLine(true);
        link.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        link.setSaveEnabled(false);
        link.setHint("Enlace del escritorio");
        link.setText(address);

        Button scan = new Button(this);
        scan.setText("Escanear QR");
        scan.setOnClickListener(view -> requestScan(link.getText().toString()));
        layout.addView(scan);

        if (message != null) {
            TextView status = new TextView(this);
            status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
            status.setText(message);
            layout.addView(status);
        }
        layout.addView(link);

        Button connect = new Button(this);
        connect.setText("Conectar con enlace");
        connect.setOnClickListener(view -> {
            Uri url = pairingAddress(link.getText().toString().trim());
            if (url == null) {
                link.setError("Pega el enlace completo que muestra el escritorio en tu red local.");
                return;
            }
            InputMethodManager keyboard = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            keyboard.hideSoftInputFromWindow(link.getWindowToken(), 0);
            openRemote(url);
        });
        layout.addView(connect);
        setContentView(layout);
    }

    private void requestScan(String address) {
        manualAddress = address;
        if (!getPackageManager().hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
            showPairing(address, "Puedes conectar con el enlace si el teléfono no dispone de cámara.");
        } else if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            startScanner();
        } else {
            requestPermissions(new String[]{Manifest.permission.CAMERA}, REQUEST_CAMERA);
        }
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(requestCode, permissions, results);
        if (requestCode != REQUEST_CAMERA) {
            return;
        }
        if (results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED) {
            startScanner();
        } else {
            showPairing(manualAddress, "Para escanear, permite el acceso a la cámara. También puedes pegar el enlace.");
        }
    }

    @SuppressWarnings("deprecation")
    private void startScanner() {
        ScanOptions options = new ScanOptions();
        options.setCaptureActivity(DesktopQrActivity.class);
        options.setDesiredBarcodeFormats(ScanOptions.QR_CODE);
        options.setPrompt("Enfoca el código QR de 404 Hz en la computadora");
        options.setBeepEnabled(false);
        startActivityForResult(options.createScanIntent(this), SCAN_DESKTOP);
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != SCAN_DESKTOP || resultCode != RESULT_OK) {
            return;
        }
        String text = ScanIntentResult.parseActivityResult(resultCode, data).getContents();
        Uri address = text == null ? null : pairingAddress(text.trim());
        if (address == null) {
            showPairing(manualAddress, "Escanea el código QR que aparece en Teléfono de 404 Hz.");
        } else {
            openRemote(address);
        }
    }

    @SuppressWarnings("deprecation")
    private boolean bindLocalNetwork() {
        // El proceso del mando puede usar Wi-Fi local aunque Android prefiera los datos móviles.
        ConnectivityManager connectivity = getSystemService(ConnectivityManager.class);
        for (Network network : connectivity.getAllNetworks()) {
            NetworkCapabilities capabilities = connectivity.getNetworkCapabilities(network);
            if (capabilities != null && !capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
                && (capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                    || capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET))
                && connectivity.bindProcessToNetwork(network)) {
                return true;
            }
        }
        return false;
    }

    private void openRemote(Uri address) {
        if (!bindLocalNetwork()) {
            showPairing(address.toString(), "Conecta el teléfono a la red local de la computadora y vuelve a intentar.");
            return;
        }
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        Button disconnect = new Button(this);
        disconnect.setText("Desconectar");
        disconnect.setOnClickListener(view -> finish());
        layout.addView(disconnect);

        TextView loading = new TextView(this);
        loading.setText("Conectando con 404 Hz…");
        layout.addView(loading);

        WebView web = new WebView(this);
        remote = web;
        WebSettings settings = web.getSettings();
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setJavaScriptEnabled(true);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);

        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return true;
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                Uri uri = request.getUrl();
                boolean session = "http".equals(uri.getScheme()) && address.getPort() == uri.getPort()
                    && address.getHost().equals(uri.getHost())
                    && address.getEncodedQuery().equals(uri.getEncodedQuery());
                String path = uri.getEncodedPath();
                String method = request.getMethod();
                if (session && (("GET".equals(method) && ("/".equals(path) || "/events".equals(path)))
                        || ("POST".equals(method) && "/cmd".equals(path)))) {
                    return null;
                }
                return new WebResourceResponse("text/plain", "UTF-8", 403, "Forbidden",
                    Collections.emptyMap(), new ByteArrayInputStream(new byte[0]));
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                loading.setVisibility(View.GONE);
            }

            @Override
            public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (request.isForMainFrame() && remote == view) {
                    showPairing(address.toString(), "No se pudo conectar. Revisa el Wi-Fi y activa Teléfono en 404 Hz.");
                }
            }

            @Override
            public void onReceivedHttpError(WebView view, WebResourceRequest request, WebResourceResponse response) {
                if (request.isForMainFrame() && remote == view) {
                    showPairing(address.toString(), "El escritorio rechazó el enlace. Copia el enlace actual de 404 Hz.");
                }
            }
        });
        layout.addView(web, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        setContentView(layout);
        web.loadUrl(address.toString());
    }

    private void closeRemote() {
        if (remote != null) {
            WebView web = remote;
            remote = null;
            web.stopLoading();
            ((ViewGroup) web.getParent()).removeView(web);
            web.destroy();
            getSystemService(ConnectivityManager.class).bindProcessToNetwork(null);
        }
    }

    @Override
    protected void onDestroy() {
        closeRemote();
        super.onDestroy();
    }
}
