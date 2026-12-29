package app.hz404.mobile;

import android.app.NativeActivity;
import android.content.ClipData;
import android.content.Intent;
import android.database.Cursor;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.util.Log;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.LinkedHashSet;
import java.util.Set;
import java.util.UUID;
import org.json.JSONArray;

public final class MainActivity extends NativeActivity {
    private static final int PICK_AUDIO = 404;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        setVolumeControlStream(AudioManager.STREAM_MUSIC);
        receiveShare(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        receiveShare(intent);
    }

    private void receiveShare(Intent intent) {
        if (intent != null && Intent.ACTION_SEND.equals(intent.getAction()) && "text/plain".equals(intent.getType())) {
            CharSequence text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT);
            if (text != null && text.length() <= 2048) {
                publish("youtube-share", text.toString());
            }
        }
    }

    public void openDesktopRemote() {
        runOnUiThread(() -> startActivity(new Intent(this, DesktopRemoteActivity.class)));
    }

    private volatile int youtubePercent;

    public int youtubePercent() {
        return youtubePercent;
    }

    /** Se llama desde un hilo de trabajo. Devuelve los resultados, o el motivo del fallo empezando por «!». */
    public String youtubeSearch(String query, int limit) {
        try {
            return YoutubeAudio.search(query, limit);
        } catch (Exception | LinkageError e) {
            return reason(e);
        }
    }

    /** Baja una canción a la carpeta de audio. Se llama desde un hilo de trabajo. */
    public String youtubeFetch(String id) {
        youtubePercent = 0;
        File folder = new File(new File(getFilesDir(), "audio"), UUID.randomUUID().toString());
        try {
            return YoutubeAudio.fetch(id, folder, percent -> youtubePercent = percent);
        } catch (Exception | LinkageError e) {
            folder.delete();
            return reason(e);
        }
    }

    private static String reason(Throwable error) {
        Log.w("404Hz", "YouTube", error);
        if (error instanceof YoutubeAudio.Problem) {
            return "!" + error.getMessage();
        }
        return error instanceof IOException ? "!No hay conexión con YouTube. Revisa tu Internet e inténtalo de nuevo."
            : "!YouTube cambió algo y no se pudo leer. Actualiza 404 Hz desde el launcher.";
    }

    @SuppressWarnings("deprecation")
    public void pickAudio(boolean multiple) {
        runOnUiThread(() -> {
            Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            picker.addCategory(Intent.CATEGORY_OPENABLE);
            picker.setType("audio/*");
            picker.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multiple);
            try {
                startActivityForResult(picker, PICK_AUDIO);
            } catch (RuntimeException e) {
                publish("import-result", "error");
                Log.w("404Hz", "No se pudo abrir el selector", e);
            }
        });
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK_AUDIO) {
            return;
        }
        if (result != RESULT_OK || data == null) {
            publish("import-result", "cancelled");
            return;
        }
        Set<Uri> paths = new LinkedHashSet<>();
        ClipData selection = data.getClipData();
        if (selection != null) {
            for (int i = 0; i < selection.getItemCount(); i++) {
                paths.add(selection.getItemAt(i).getUri());
            }
        } else if (data.getData() != null) {
            paths.add(data.getData());
        }
        new Thread(() -> {
            JSONArray imported = new JSONArray();
            for (Uri path : paths) {
                if (path == null) {
                    continue;
                }
                try {
                    imported.put(copyAudio(path).getAbsolutePath());
                } catch (IOException | RuntimeException e) {
                    Log.w("404Hz", "No se pudo importar el archivo elegido", e);
                }
            }
            publish("import-result", imported.length() > 0 ? imported.toString() : "error");
        }, "404hz-import").start();
    }

    private File copyAudio(Uri uri) throws IOException {
        String name = null;
        try (Cursor cursor = getContentResolver().query(
                uri, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                name = cursor.getString(0);
            }
        }
        if (name == null || name.trim().isEmpty()) {
            throw new IOException("El proveedor no indicó el nombre del archivo");
        }
        name = name.replace('/', '_').replace('\\', '_').replace((char) 0, '_');
        if (name.startsWith(".")) {
            name = "Audio" + name;
        }

        File folder = new File(new File(getFilesDir(), "audio"), UUID.randomUUID().toString());
        if (!folder.mkdirs()) {
            throw new IOException("No se pudo crear la carpeta de audio");
        }
        File destination = new File(folder, name);
        File partial = new File(folder, "import.partial");
        try (InputStream source = getContentResolver().openInputStream(uri)) {
            if (source == null) {
                throw new IOException("Sin acceso al archivo elegido");
            }
            Files.copy(source, partial.toPath());
            Files.move(partial.toPath(), destination.toPath(), StandardCopyOption.ATOMIC_MOVE);
        } finally {
            if (!destination.isFile()) {
                partial.delete();
                folder.delete();
            }
        }
        return destination;
    }

    private void publish(String name, String state) {
        File result = new File(getFilesDir(), name);
        File partial = new File(getFilesDir(), name + ".partial");
        try {
            Files.write(partial.toPath(), state.getBytes(StandardCharsets.UTF_8));
            Files.move(partial.toPath(), result.toPath(), StandardCopyOption.ATOMIC_MOVE,
                StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException e) {
            Log.w("404Hz", "No se pudo indicar el estado de la importación", e);
        }
    }
}
