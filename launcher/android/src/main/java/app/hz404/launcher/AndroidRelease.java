package app.hz404.launcher;

import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.os.Build;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import javax.net.ssl.HttpsURLConnection;

final class AndroidRelease {
    static final String APP_PACKAGE = "app.hz404.mobile";
    private static final String SIGNER = "5a13c96dc5ae0c5a18da421e9a545382fb954b187b03b5c31ba9b66cc4905065";
    private static final String RELEASE_API =
        "https://api.github.com/repos/IviOlivos18/404hz/releases/tags/android";
    private static final String DOWNLOADS =
        "https://github.com/IviOlivos18/404hz/releases/download/android/";
    private static final Pattern APK = Pattern.compile("404Hz-Android-(\\d{1,5}\\.\\d{1,5}\\.\\d{1,5})\\.apk");
    private static final int METADATA_LIMIT = 512 * 1024;
    private static final long APK_LIMIT = 200L * 1024 * 1024;

    interface Progress {
        void update(int percent);
    }

    final String version;
    private final String name;
    private final long size;
    private final String digest;

    private AndroidRelease(String version, String name, long size, String digest) {
        this.version = version;
        this.name = name;
        this.size = size;
        this.digest = digest;
    }

    static AndroidRelease latest() throws IOException, JSONException {
        HttpsURLConnection connection = open(RELEASE_API);
        connection.setRequestProperty("Accept", "application/vnd.github+json");
        try (InputStream input = response(connection);
             ByteArrayOutputStream body = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[8192];
            int count;
            while ((count = input.read(buffer)) != -1) {
                if (body.size() + count > METADATA_LIMIT) {
                    throw new IOException("La información de la versión es demasiado grande.");
                }
                body.write(buffer, 0, count);
            }

            JSONObject release = new JSONObject(new String(body.toByteArray(), StandardCharsets.UTF_8));
            JSONArray assets = release.getJSONArray("assets");
            AndroidRelease newest = null;
            for (int i = 0; i < assets.length(); i++) {
                JSONObject asset = assets.getJSONObject(i);
                String name = asset.optString("name");
                Matcher match = APK.matcher(name);
                long size = asset.optLong("size");
                String digest = asset.optString("digest");
                if (!match.matches() || size <= 0 || size > APK_LIMIT
                        || !digest.matches("sha256:[a-f0-9]{64}")) {
                    continue;
                }
                String version = match.group(1);
                if (newest == null || compare(version, newest.version) > 0) {
                    newest = new AndroidRelease(version, name, size, digest.substring(7));
                }
            }
            if (newest == null) {
                throw new IOException("Todavía no hay una versión de 404 Hz para Android.");
            }
            return newest;
        } finally {
            connection.disconnect();
        }
    }

    File download(File folder, PackageManager packages, Progress progress)
            throws IOException, NoSuchAlgorithmException {
        if (!folder.isDirectory() && !folder.mkdirs()) {
            throw new IOException("No se pudo crear la carpeta de instalación.");
        }
        File partial = new File(folder, "pending.apk");
        File apk = new File(folder, "404Hz.apk");
        HttpsURLConnection connection = open(DOWNLOADS + name);
        try {
            MessageDigest hash = MessageDigest.getInstance("SHA-256");
            try (InputStream input = response(connection);
                 FileOutputStream output = new FileOutputStream(partial)) {
                byte[] buffer = new byte[64 * 1024];
                long received = 0;
                int percent = -1;
                int count;
                while ((count = input.read(buffer)) != -1) {
                    received += count;
                    if (received > size || Thread.currentThread().isInterrupted()) {
                        throw new IOException("La descarga se interrumpió.");
                    }
                    hash.update(buffer, 0, count);
                    output.write(buffer, 0, count);
                    int updated = (int) (received * 100 / size);
                    if (updated != percent) {
                        progress.update(updated);
                        percent = updated;
                    }
                }
                if (received != size || !digest.equals(hex(hash.digest()))) {
                    throw new IOException("La descarga no pasó la verificación de integridad.");
                }
            }
            verifyPackage(packages, partial);
            Files.move(partial.toPath(), apk.toPath(), StandardCopyOption.REPLACE_EXISTING);
            return apk;
        } finally {
            connection.disconnect();
            partial.delete();
        }
    }

    @SuppressWarnings("deprecation")
    private void verifyPackage(PackageManager packages, File apk)
            throws IOException, NoSuchAlgorithmException {
        boolean modern = Build.VERSION.SDK_INT >= 28;
        PackageInfo info = packages.getPackageArchiveInfo(apk.getAbsolutePath(),
            modern ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES);
        if (info == null || !APP_PACKAGE.equals(info.packageName)
                || !(version + "-mobile").equals(info.versionName)) {
            throw new IOException("El archivo no corresponde a 404 Hz para Android.");
        }
        Signature[] signatures = modern
            ? (info.signingInfo == null ? null : info.signingInfo.getApkContentsSigners())
            : info.signatures;
        if (signatures == null || signatures.length != 1
                || !SIGNER.equals(hex(MessageDigest.getInstance("SHA-256").digest(signatures[0].toByteArray())))) {
            throw new IOException("La firma de la app no coincide con la de 404 Hz.");
        }
    }

    private static HttpsURLConnection open(String url) throws IOException {
        HttpsURLConnection connection = (HttpsURLConnection) new URL(url).openConnection();
        connection.setUseCaches(false);
        connection.setConnectTimeout(12000);
        connection.setReadTimeout(20000);
        return connection;
    }

    private static InputStream response(HttpsURLConnection connection) throws IOException {
        int code = connection.getResponseCode();
        if (code != 200) {
            throw new IOException("GitHub no pudo entregar la versión de Android (HTTP " + code + ").");
        }
        return connection.getInputStream();
    }

    private static int compare(String left, String right) {
        String[] a = left.split("\\.");
        String[] b = right.split("\\.");
        for (int i = 0; i < 3; i++) {
            int result = Integer.compare(Integer.parseInt(a[i]), Integer.parseInt(b[i]));
            if (result != 0) return result;
        }
        return 0;
    }

    private static String hex(byte[] bytes) {
        StringBuilder result = new StringBuilder(bytes.length * 2);
        for (byte value : bytes) {
            result.append(Character.forDigit((value >>> 4) & 0xf, 16));
            result.append(Character.forDigit(value & 0xf, 16));
        }
        return result.toString();
    }
}
