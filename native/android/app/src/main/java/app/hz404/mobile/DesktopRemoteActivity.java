package app.hz404.mobile;

import android.Manifest;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.net.Uri;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.Settings;
import android.text.InputType;
import android.view.Gravity;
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
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import com.journeyapps.barcodescanner.ScanIntentResult;
import com.journeyapps.barcodescanner.ScanOptions;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.util.Collections;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;
import org.json.JSONObject;

public final class DesktopRemoteActivity extends Activity {
    private static final Pattern PAIRING = Pattern.compile(
        "http://((?:[0-9]{1,3}\\.){3}[0-9]{1,3}):([1-9][0-9]{0,4})/\\?k=(?:[A-Za-z0-9_-]{16}|[0-9a-f]{24})");
    private static final int REQUEST_CAMERA = 1;
    private static final int SCAN_DESKTOP = 2;
    private static boolean webViewConfigured;

    private static final int CALL_PORT = 8786;
    private static final String HOME = "https://mando.invalid/";
    private WebView remote;
    /** Los platos que lleva la app, a la vista hasta que estén los de la computadora. */
    private WebView home;
    private FrameLayout stage;
    private String notice = "";
    /** Computadora en uso, la última que falló, y si se la está esperando. */
    private volatile Uri current;
    private Uri failed;
    private long failedAt;
    private boolean waiting;
    private boolean started;
    private final Handler clock = new Handler(Looper.getMainLooper());
    private Network bound;
    private Ear ear;
    private ConnectivityManager.NetworkCallback changes;
    private WifiManager.WifiLock lowLatency;
    private String manualAddress = "";

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (Build.VERSION.SDK_INT >= 28 && !webViewConfigured) {
            WebView.setDataDirectorySuffix("desktop");
            webViewConfigured = true;
        }
        getWindow().setStatusBarColor(0xff171719);
        getWindow().setNavigationBarColor(0xff171719);
        // Mientras se usa el mando, el wifi del teléfono no se duerme entre un movimiento y otro.
        lowLatency = getApplicationContext().getSystemService(WifiManager.class).createWifiLock(
            Build.VERSION.SDK_INT >= 29 ? WifiManager.WIFI_MODE_FULL_LOW_LATENCY : WifiManager.WIFI_MODE_FULL_HIGH_PERF, "404hz-mando");
        lowLatency.setReferenceCounted(false);
        // Los platos salen siempre primero; la computadora de la última vez se busca por detrás.
        Uri known = pairingAddress(memory().getString("enlace", ""));
        showHome(known);
    }

    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        // La ventana abierta se cierra primero, como en cualquier app.
        WebView front = home != null ? home : remote;
        if (front != null && front.canGoBack()) front.goBack();
        else if (front == null) showHome(pairingAddress(memory().getString("enlace", "")));
        else super.onBackPressed();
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

    private SharedPreferences memory() {
        return getSharedPreferences("computadora", MODE_PRIVATE);
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private Button action(LinearLayout layout, String text, boolean main) {
        Button button = new Button(this);
        button.setText(text);
        button.setAllCaps(false);
        button.setTextSize(16);
        button.setTextColor(main ? 0xff171719 : 0xfff5f0e8);
        GradientDrawable shape = new GradientDrawable();
        shape.setCornerRadius(dp(10));
        shape.setColor(main ? 0xffff9576 : 0xff2a2a2e);
        button.setBackground(shape);
        LinearLayout.LayoutParams size = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(52));
        size.topMargin = dp(12);
        layout.addView(button, size);
        return button;
    }

    private TextView text(LinearLayout layout, String words, int size, int color, int top) {
        TextView view = new TextView(this);
        view.setText(words);
        view.setTextSize(size);
        view.setTextColor(color);
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        place.topMargin = dp(top);
        layout.addView(view, place);
        return view;
    }

    private static GradientDrawable shape(int color, int radius) {
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(color);
        shape.setCornerRadius(radius);
        return shape;
    }

    private LinearLayout card(LinearLayout layout) {
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(shape(0xff232326, dp(14)));
        card.setPadding(dp(16), dp(4), dp(16), dp(16));
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        place.topMargin = dp(20);
        layout.addView(card, place);
        return card;
    }

    /** Paso numerado: el número en un círculo y el texto al lado. */
    private void step(LinearLayout layout, String number, String words) {
        LinearLayout row = new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        TextView badge = new TextView(this);
        badge.setText(number);
        badge.setTextSize(14);
        badge.setTypeface(Typeface.DEFAULT_BOLD);
        badge.setTextColor(0xffff9576);
        badge.setGravity(Gravity.CENTER);
        badge.setBackground(shape(0xff3a2c29, dp(14)));
        row.addView(badge, new LinearLayout.LayoutParams(dp(28), dp(28)));
        TextView line = new TextView(this);
        line.setText(words);
        line.setTextSize(15);
        line.setTextColor(0xfff5f0e8);
        LinearLayout.LayoutParams wide = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1);
        wide.leftMargin = dp(12);
        row.addView(line, wide);
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        place.topMargin = dp(12);
        layout.addView(row, place);
    }

    private void quiet(LinearLayout layout, String words, View.OnClickListener act) {
        Button button = action(layout, words, false);
        button.setTextSize(15);
        button.setTextColor(0xffb9b4ae);
        button.setBackground(null);
        ((LinearLayout.LayoutParams) button.getLayoutParams()).topMargin = dp(4);
        button.setOnClickListener(act);
    }

    private LinearLayout page() {
        closeRemote();
        closeHome();
        waiting = false;
        clock.removeCallbacksAndMessages(null);
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(dp(22), dp(28), dp(22), dp(22));
        text(layout, "404 Hz", 30, 0xffff9576, 0).setTypeface(Typeface.DEFAULT_BOLD);
        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(0xff171719);
        scroll.addView(layout);
        setContentView(scroll);
        return layout;
    }

    private void alone(LinearLayout layout) {
        quiet(layout, "Mezclar solo en este teléfono", view -> startActivity(new Intent(this, MainActivity.class)));
    }

    /** Emparejar: la primera vez, o para cambiar de computadora. */
    private void showPairing(String address, String message) {
        LinearLayout layout = page();
        Uri known = pairingAddress(address);
        text(layout, "Conecta tu computadora", 20, 0xfff5f0e8, 4);
        if (known != null) text(layout, "Si ya la usaste antes, entro solo en cuanto aparezca.", 15, 0xffa4a09c, 4);
        if (message != null) {
            text(layout, message, 15, 0xfff0c95a, 12).setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        }
        if (known != null) {
            action(layout, "Volver a conectar", true).setOnClickListener(view -> openRemote(known));
        }
        LinearLayout card = card(layout);
        step(card, "1", "Abre 404 Hz en la computadora y toca el icono del teléfono.");
        step(card, "2", "Usa el mismo wifi en los dos, o conéctala a la zona wifi de este teléfono.");
        step(card, "3", "Escanea el código. Solo hace falta la primera vez.");
        action(card, known == null ? "Escanear código" : "Escanear otro código", known == null)
            .setOnClickListener(view -> requestScan(address));
        action(card, "Abrir zona wifi", false).setOnClickListener(view -> openHotspot());

        // El enlace a mano casi nunca hace falta: queda guardado hasta que se pide.
        LinearLayout byHand = new LinearLayout(this);
        byHand.setOrientation(LinearLayout.VERTICAL);
        byHand.setVisibility(View.GONE);
        EditText link = new EditText(this);
        link.setSingleLine(true);
        link.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        link.setSaveEnabled(false);
        link.setHint("Pega aquí el enlace");
        byHand.addView(link);
        action(byHand, "Conectar con enlace", false).setOnClickListener(view -> {
            Uri url = pairingAddress(link.getText().toString().trim());
            if (url == null) {
                link.setError("Pega el enlace completo que copiaste en la computadora.");
                return;
            }
            InputMethodManager keyboard = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            keyboard.hideSoftInputFromWindow(link.getWindowToken(), 0);
            pair(url);
        });
        quiet(layout, "Usar un enlace", view -> {
            waiting = false;
            view.setVisibility(View.GONE);
            byHand.setVisibility(View.VISIBLE);
            link.requestFocus();
        });
        layout.addView(byHand);
        alone(layout);
    }

    private void showHome(Uri known) {
        ensureHome();
        if (known == null) say("Toca aquí para conectar tu computadora");
        else openRemote(known);
    }

    /** Computadora emparejada que no aparece: se la busca sola, con los platos a la vista. */
    private void showSearch(Uri address) {
        closeRemote();
        ensureHome();
        say("Buscando tu computadora… Toca aquí");
        search(address);
    }

    private void search(Uri address) {
        waiting = true;
        clock.removeCallbacksAndMessages(null);
        clock.postDelayed(() -> probe(address), 2500);
    }

    private void say(String words) {
        notice = words;
        if (home != null) home.evaluateJavascript("window.estado&&estado(" + JSONObject.quote(words) + ")", null);
    }

    private void ensureHome() {
        if (home != null) return;
        stage = new FrameLayout(this);
        stage.setBackgroundColor(0xff171619);
        WebView web = new WebView(this);
        home = web;
        web.setBackgroundColor(0xff171619);
        web.getSettings().setJavaScriptEnabled(true);
        web.getSettings().setAllowFileAccess(false);
        web.getSettings().setAllowContentAccess(false);
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                wantsPairing(request.getUrl());
                return true;
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                Uri uri = request.getUrl();
                String file = "/".equals(uri.getPath()) ? "mando.html" : !"/letra".equals(uri.getPath()) ? null
                    : "1".equals(uri.getQueryParameter("b")) ? "JetBrainsMono-Bold.ttf" : "JetBrainsMono-Regular.ttf";
                try {
                    if (file != null) return new WebResourceResponse(
                        file.endsWith("html") ? "text/html" : "font/ttf", "UTF-8", getAssets().open(file));
                } catch (IOException missing) {
                    // Se contesta como a cualquier otra dirección.
                }
                return new WebResourceResponse("text/plain", "UTF-8", 403, "Forbidden",
                    Collections.emptyMap(), new ByteArrayInputStream(new byte[0]));
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                if (home == view) say(notice);
            }
        });
        stage.addView(web);
        setContentView(stage);
        web.loadUrl(HOME);
    }

    private void closeHome() {
        if (home == null) return;
        WebView web = home;
        home = null;
        web.stopLoading();
        ((ViewGroup) web.getParent()).removeView(web);
        web.destroy();
    }

    /** El aviso de los platos lleva a la pantalla de conectar. */
    private void wantsPairing(Uri link) {
        if (!"hz404:conectar".equals(link.toString())) return;
        boolean working = remote != null && home == null;
        String known = memory().getString("enlace", "");
        runOnUiThread(() -> {
            showPairing(known, null);
            Uri address = pairingAddress(known);
            // Con la computadora ya en uso, aquí se viene a cambiarla: no se vuelve a entrar sola.
            if (!working && address != null) search(address);
        });
    }

    /** Por si el anuncio no llega: se prueba la última dirección cada poco. */
    private void probe(Uri address) {
        if (!waiting || isDestroyed()) return;
        boolean ready = started && bindLocalNetwork(address);
        new Thread(() -> {
            boolean found = ready && reaches(address);
            runOnUiThread(() -> {
                if (!waiting || isDestroyed()) return;
                if (found) openRemote(address);
                else {
                    bind(null);
                    clock.postDelayed(() -> probe(address), 2500);
                }
            });
        }).start();
    }

    private static boolean reaches(Uri address) {
        try (Socket probe = new Socket()) {
            probe.connect(new InetSocketAddress(address.getHost(), address.getPort()), 700);
            return true;
        } catch (IOException no) {
            return false;
        }
    }

    private void pair(Uri address) {
        memory().edit().putString("enlace", address.toString()).apply();
        openRemote(address);
    }

    /** La pantalla de zona wifi no tiene nombre oficial en Android; si no está, se abren los ajustes de red. */
    private void openHotspot() {
        for (Intent page : new Intent[]{
            new Intent().setClassName("com.android.settings", "com.android.settings.TetherSettings"),
            new Intent(Settings.ACTION_WIRELESS_SETTINGS), new Intent(Settings.ACTION_SETTINGS)}) {
            try {
                startActivity(page);
                return;
            } catch (ActivityNotFoundException | SecurityException next) {
                // Se prueba la siguiente.
            }
        }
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
            pair(address);
        }
    }

    private static boolean sameSubnet(InetAddress mine, int prefix, InetAddress other) {
        byte[] a = mine.getAddress();
        byte[] b = other.getAddress();
        if (a.length != b.length || prefix < 8) return false;
        for (int bit = 0; bit < prefix; bit++) {
            int mask = 0x80 >> (bit % 8);
            if ((a[bit / 8] & mask) != (b[bit / 8] & mask)) return false;
        }
        return true;
    }

    /** Elige por dónde se llega a la computadora: el wifi al que está unido el teléfono, o la zona wifi que él mismo da. */
    @SuppressWarnings("deprecation")
    private boolean bindLocalNetwork(Uri address) {
        ConnectivityManager connectivity = getSystemService(ConnectivityManager.class);
        InetAddress computer;
        try {
            computer = InetAddress.getByName(address.getHost());
        } catch (IOException impossible) {
            return false;
        }
        Network other = null;
        for (Network network : connectivity.getAllNetworks()) {
            NetworkCapabilities capabilities = connectivity.getNetworkCapabilities(network);
            if (capabilities == null || capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
                || !(capabilities.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                    || capabilities.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET))) continue;
            LinkProperties link = connectivity.getLinkProperties(network);
            if (link != null) for (LinkAddress mine : link.getLinkAddresses()) {
                if (sameSubnet(mine.getAddress(), mine.getPrefixLength(), computer)) return bind(network);
            }
            other = network;
        }
        // Zona wifi o cable USB: Android no los cuenta como una red a la que unirse, pero la computadora está ahí.
        try {
            for (NetworkInterface face : Collections.list(NetworkInterface.getNetworkInterfaces())) {
                if (!face.isUp() || face.isLoopback()) continue;
                for (InterfaceAddress mine : face.getInterfaceAddresses()) {
                    if (sameSubnet(mine.getAddress(), mine.getNetworkPrefixLength(), computer)) {
                        bind(null);
                        return true;
                    }
                }
            }
        } catch (IOException ignored) {
            // Sin lista de redes solo queda el wifi.
        }
        return other != null && bind(other);
    }

    private boolean bind(Network network) {
        bound = network;
        return getSystemService(ConnectivityManager.class).bindProcessToNetwork(network) || network == null;
    }

    @Override
    protected void onStart() {
        super.onStart();
        started = true;
        ear = new Ear();
        ear.start();
        ConnectivityManager connectivity = getSystemService(ConnectivityManager.class);
        changes = new ConnectivityManager.NetworkCallback() {
            @Override
            public void onAvailable(Network network) {
                runOnUiThread(() -> {
                    if (remote != null && bound == null && current != null) bindLocalNetwork(current);
                    listenAgain();
                });
            }

            @Override
            public void onLost(Network network) {
                runOnUiThread(() -> {
                    if (network.equals(bound)) bind(null);
                    listenAgain();
                });
            }
        };
        connectivity.registerNetworkCallback(
            new NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build(), changes);
    }

    @Override
    protected void onStop() {
        getSystemService(ConnectivityManager.class).unregisterNetworkCallback(changes);
        ear.end();
        started = false;
        super.onStop();
    }

    private void listenAgain() {
        if (ear != null) ear.reopen();
    }

    /** Dirección de un anuncio, si lo firma la computadora ya emparejada y viene de donde dice. */
    static Uri heard(String text, String from, String key) {
        String[] part = text.split(" ");
        if (part.length != 4 || !"404HZ1".equals(part[0]) || !part[1].equals(from)) return null;
        try {
            Mac mac = Mac.getInstance("HmacSHA256");
            mac.init(new SecretKeySpec(key.getBytes(StandardCharsets.US_ASCII), "HmacSHA256"));
            byte[] sign = mac.doFinal((part[0] + " " + part[1] + " " + part[2]).getBytes(StandardCharsets.US_ASCII));
            StringBuilder hex = new StringBuilder();
            for (byte b : sign) hex.append(String.format(Locale.ROOT, "%02x", b));
            if (!MessageDigest.isEqual(hex.toString().getBytes(StandardCharsets.US_ASCII),
                part[3].getBytes(StandardCharsets.US_ASCII))) return null;
        } catch (GeneralSecurityException impossible) {
            return null;
        }
        return pairingAddress("http://" + part[1] + ":" + part[2] + "/?k=" + key);
    }

    /** La computadora se anuncia cada segundo: así se la encuentra aunque cambie de red o de dirección. */
    private final class Ear extends Thread {
        private volatile boolean done;
        private volatile DatagramSocket socket;

        void reopen() {
            DatagramSocket now = socket;
            if (now != null) now.close();
        }

        void end() {
            done = true;
            reopen();
            interrupt();
        }

        @Override
        public void run() {
            WifiManager.MulticastLock lock = getApplicationContext().getSystemService(WifiManager.class)
                .createMulticastLock("404hz-anuncio");
            lock.acquire();
            try {
                while (!done) {
                    try (DatagramSocket open = new DatagramSocket(null)) {
                        socket = open;
                        open.setReuseAddress(true);
                        open.bind(new InetSocketAddress(CALL_PORT));
                        byte[] room = new byte[256];
                        while (!done) {
                            DatagramPacket packet = new DatagramPacket(room, room.length);
                            open.receive(packet);
                            answer(new String(room, 0, packet.getLength(), StandardCharsets.US_ASCII),
                                packet.getAddress().getHostAddress());
                        }
                    } catch (IOException again) {
                        if (!done) pause();
                    }
                }
            } finally {
                lock.release();
            }
        }

        private void pause() {
            try {
                Thread.sleep(300);
            } catch (InterruptedException stop) {
                // Se cierra la pantalla.
            }
        }

        private void answer(String text, String from) {
            Uri known = pairingAddress(memory().getString("enlace", ""));
            if (known == null) return;
            Uri found = heard(text, from, known.getQueryParameter("k"));
            if (found == null) return;
            Uri using = current;
            // Con la computadora en dos redes llegan dos anuncios: solo se cambia si la dirección en uso ya no responde.
            if (using != null && (using.equals(found) || reaches(using))) return;
            runOnUiThread(() -> {
                boolean justFailed = found.equals(failed) && SystemClock.elapsedRealtime() - failedAt < 10000;
                if (!done && !justFailed && (using == null ? waiting && remote == null : using.equals(current))) openRemote(found);
            });
        }
    }

    private void openRemote(Uri address) {
        closeRemote();
        if (!bindLocalNetwork(address)) {
            showSearch(address);
            return;
        }
        waiting = false;
        clock.removeCallbacksAndMessages(null);
        current = address;
        lowLatency.acquire();
        ensureHome();
        say("Conectando con tu computadora…");
        // Una dirección muerta puede tardar minutos en dar error.
        clock.postDelayed(() -> {
            if (home != null && address.equals(current)) lost(address);
        }, 7000);

        WebView web = new WebView(this);
        remote = web;
        web.setBackgroundColor(0xff1b1b1e);
        WebSettings settings = web.getSettings();
        settings.setUserAgentString(settings.getUserAgentString() + " 404Hz-app");
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setJavaScriptEnabled(true);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);

        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                wantsPairing(request.getUrl());
                return true;
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                Uri uri = request.getUrl();
                boolean computer = "http".equals(uri.getScheme()) && address.getPort() == uri.getPort()
                    && address.getHost().equals(uri.getHost());
                String path = uri.getEncodedPath();
                boolean session = computer && address.getEncodedQuery().equals(uri.getEncodedQuery());
                String method = request.getMethod();
                if (computer && "GET".equals(method) && "/letra".equals(path)
                    && address.getQueryParameter("k").equals(uri.getQueryParameter("k"))) return null;
                if (session && (("GET".equals(method) && ("/".equals(path) || "/events".equals(path)))
                        || ("POST".equals(method) && "/cmd".equals(path)))) {
                    return null;
                }
                return new WebResourceResponse("text/plain", "UTF-8", 403, "Forbidden",
                    Collections.emptyMap(), new ByteArrayInputStream(new byte[0]));
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                view.postVisualStateCallback(0, new WebView.VisualStateCallback() {
                    @Override
                    public void onComplete(long request) {
                        if (remote != view) return;
                        clock.removeCallbacksAndMessages(null);
                        closeHome();
                    }
                });
                if (remote == view) memory().edit().putString("enlace", address.toString()).apply();
            }

            @Override
            public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (request.isForMainFrame() && remote == view) {
                    lost(address);
                }
            }

            @Override
            public void onReceivedHttpError(WebView view, WebResourceRequest request, WebResourceResponse response) {
                if (request.isForMainFrame() && remote == view) {
                    memory().edit().remove("enlace").apply();
                    closeRemote();
                    ensureHome();
                    clock.removeCallbacksAndMessages(null);
                    say("El código cambió. Toca para escanear el nuevo");
                }
            }
        });
        stage.addView(web, 0);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        web.loadUrl(address.toString());
    }

    private void lost(Uri address) {
        failed = address;
        failedAt = SystemClock.elapsedRealtime();
        showSearch(address);
    }

    private void closeRemote() {
        if (remote != null) {
            WebView web = remote;
            remote = null;
            current = null;
            if (lowLatency.isHeld()) lowLatency.release();
            web.stopLoading();
            ((ViewGroup) web.getParent()).removeView(web);
            web.destroy();
            bind(null);
        }
    }

    @Override
    protected void onDestroy() {
        waiting = false;
        clock.removeCallbacksAndMessages(null);
        closeRemote();
        closeHome();
        super.onDestroy();
    }
}
