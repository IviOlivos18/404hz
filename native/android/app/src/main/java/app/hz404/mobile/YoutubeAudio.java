package app.hz404.mobile;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.InterruptedIOException;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.schabi.newpipe.extractor.InfoItem;
import org.schabi.newpipe.extractor.ListExtractor.InfoItemsPage;
import org.schabi.newpipe.extractor.MediaFormat;
import org.schabi.newpipe.extractor.NewPipe;
import org.schabi.newpipe.extractor.Page;
import org.schabi.newpipe.extractor.ServiceList;
import org.schabi.newpipe.extractor.downloader.Downloader;
import org.schabi.newpipe.extractor.downloader.Request;
import org.schabi.newpipe.extractor.downloader.Response;
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException;
import org.schabi.newpipe.extractor.linkhandler.SearchQueryHandler;
import org.schabi.newpipe.extractor.localization.Localization;
import org.schabi.newpipe.extractor.search.SearchInfo;
import org.schabi.newpipe.extractor.services.youtube.linkHandler.YoutubeSearchQueryHandlerFactory;
import org.schabi.newpipe.extractor.stream.AudioStream;
import org.schabi.newpipe.extractor.stream.DeliveryMethod;
import org.schabi.newpipe.extractor.stream.StreamInfoItem;
import org.schabi.newpipe.extractor.stream.StreamInfo;

/** Busca canciones y baja su audio de YouTube. */
final class YoutubeAudio {
    /** Un plato guarda la canción entera en memoria. */
    static final int LONGEST = 15 * 60;
    private static final long LARGEST = 40L << 20;
    private static final int CHUNK = 1 << 20;
    private static final String AGENT = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:128.0) Gecko/20100101 Firefox/128.0";
    private static final Pattern VIDEO_ID = Pattern.compile("(?:v=|youtu\\.be/)([A-Za-z0-9_-]{11})");
    private static boolean ready;

    /** Un fallo que se puede enseñar tal cual a la persona. */
    static final class Problem extends IOException {
        Problem(String message) { super(message); }
    }

    interface Progress { void at(int percent); }

    private YoutubeAudio() { }

    private static synchronized void prepare() {
        if (!ready) {
            NewPipe.init(new Http(), new Localization("en", "GB"));
            ready = true;
        }
    }

    /** Resultados de YouTube tal cual, en su orden: [{id,title,channel,dur}]. */
    static String search(String query, int limit) throws IOException, JSONException {
        prepare();
        if (limit <= 0) limit = 50;
        limit = Math.min(limit, 200);
        JSONArray found = new JSONArray();
        Set<String> seen = new HashSet<>();
        try {
            SearchQueryHandler search = ServiceList.YouTube.getSearchQHFactory().fromQuery(
                query, List.of(YoutubeSearchQueryHandlerFactory.VIDEOS), null);
            SearchInfo results = SearchInfo.getInfo(ServiceList.YouTube, search);
            List<InfoItem> items = results.getRelatedItems();
            Page page = results.hasNextPage() ? results.getNextPage() : null;
            int pages = 1;
            while (true) {
                for (InfoItem item : items) {
                    if (found.length() >= limit) break;
                    if (!(item instanceof StreamInfoItem)) continue;
                    StreamInfoItem video = (StreamInfoItem) item;
                    String url = video.getUrl();
                    Matcher id = VIDEO_ID.matcher(url);
                    if (!id.find() || !seen.add(id.group(1))) continue;
                    found.put(new JSONObject().put("id", id.group(1)).put("title", video.getName())
                        .put("channel", video.getUploaderName()).put("dur", video.getDuration()));
                }
                if (found.length() >= limit || page == null || pages >= 12) break;
                try {
                    InfoItemsPage<InfoItem> more = SearchInfo.getMoreItems(ServiceList.YouTube, search, page);
                    items = more.getItems();
                    page = more.hasNextPage() ? more.getNextPage() : null;
                } catch (Exception next) {
                    break;
                }
                pages++;
            }
        } catch (IOException error) {
            throw error;
        } catch (Exception error) {
            throw new Problem("No pude buscar canciones en YouTube. Inténtalo más tarde.");
        }
        return found.toString();
    }

    /** Baja el audio a la carpeta y devuelve {path,title,artist}. */
    static String fetch(String id, File folder, Progress progress) throws IOException, JSONException {
        if (!id.matches("[A-Za-z0-9_-]{11}")) throw new Problem("Ese enlace no es de un vídeo de YouTube.");
        prepare();
        StreamInfo info;
        try {
            info = StreamInfo.getInfo(ServiceList.YouTube, "https://www.youtube.com/watch?v=" + id);
        } catch (IOException error) {
            throw error;
        } catch (Exception error) {
            throw new Problem("YouTube no dejó abrir este vídeo. Prueba con otro.");
        }
        if (info.getDuration() <= 0 || info.getDuration() > LONGEST) {
            throw new Problem("Solo caben canciones de hasta " + LONGEST / 60 + " minutos.");
        }
        AudioStream best = null;
        for (AudioStream stream : info.getAudioStreams()) {
            if (stream.isUrl() && stream.getDeliveryMethod() == DeliveryMethod.PROGRESSIVE_HTTP
                    && stream.getFormat() == MediaFormat.M4A
                    && (best == null || stream.getAverageBitrate() > best.getAverageBitrate())) {
                best = stream;
            }
        }
        if (best == null) throw new Problem("Este vídeo no ofrece audio compatible. Prueba con otro.");
        if (!folder.isDirectory() && !folder.mkdirs()) throw new IOException("Sin carpeta de audio");
        String name = info.getName().replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", " ").replaceAll("\\s+", " ").trim();
        if (name.length() > 80) name = name.substring(0, 80).trim();
        while (name.startsWith(".")) name = name.substring(1);
        File target = new File(folder, (name.isEmpty() ? id : name) + ".m4a");
        File partial = new File(folder, "import.partial");
        try {
            download(best.getContent(), partial, progress);
            if (!partial.renameTo(target)) throw new IOException("No se pudo guardar");
        } finally {
            partial.delete();
        }
        return new JSONObject().put("path", target.getAbsolutePath()).put("title", info.getName())
            .put("artist", info.getUploaderName()).toString();
    }

    /** Por trozos: de una vez, YouTube lo sirve a la velocidad de reproducción. */
    private static void download(String url, File target, Progress progress) throws IOException {
        long done = 0, total = -1;
        try (OutputStream output = Files.newOutputStream(target.toPath())) {
            while (total < 0 || done < total) {
                if (Thread.currentThread().isInterrupted()) throw new InterruptedIOException();
                HttpURLConnection connection = open(url);
                connection.setRequestProperty("Range", "bytes=" + done + "-" + (done + CHUNK - 1));
                try {
                    if (connection.getResponseCode() != 206) {
                        throw new Problem("YouTube no dejó bajar este audio (" + connection.getResponseCode() + "). Prueba con otro.");
                    }
                    String range = connection.getHeaderField("Content-Range");
                    total = Long.parseLong(range.substring(range.lastIndexOf('/') + 1));
                    if (total > LARGEST) throw new Problem("Ese audio es demasiado grande.");
                    long before = done;
                    byte[] buffer = new byte[32 * 1024];
                    try (InputStream input = connection.getInputStream()) {
                        int count;
                        while ((count = input.read(buffer)) != -1) {
                            output.write(buffer, 0, count);
                            done += count;
                        }
                    }
                    if (done == before) throw new IOException("Descarga vacía");
                } catch (NullPointerException | NumberFormatException error) {
                    throw new IOException("Respuesta inesperada", error);
                } finally {
                    connection.disconnect();
                }
                progress.at((int) (done * 100 / total));
            }
        }
    }

    private static HttpURLConnection open(String url) throws IOException {
        if (!url.startsWith("https://")) throw new IOException("Enlace no seguro");
        HttpURLConnection connection = (HttpURLConnection) new URL(url).openConnection();
        connection.setConnectTimeout(10_000);
        connection.setReadTimeout(20_000);
        connection.setRequestProperty("User-Agent", AGENT);
        return connection;
    }

    private static byte[] all(InputStream source) throws IOException {
        if (source == null) return new byte[0];
        try (InputStream input = source) {
            ByteArrayOutputStream bytes = new ByteArrayOutputStream();
            byte[] buffer = new byte[16 * 1024];
            int count;
            while ((count = input.read(buffer)) != -1) {
                if (bytes.size() + count > 16 << 20) throw new IOException("Respuesta demasiado grande");
                bytes.write(buffer, 0, count);
            }
            return bytes.toByteArray();
        }
    }

    private static final class Http extends Downloader {
        @Override
        public Response execute(Request request) throws IOException, ReCaptchaException {
            HttpURLConnection connection = open(request.url());
            try {
                connection.setRequestMethod(request.httpMethod());
                for (Map.Entry<String, List<String>> header : request.headers().entrySet()) {
                    boolean first = true;
                    for (String value : header.getValue()) {
                        if (first) connection.setRequestProperty(header.getKey(), value);
                        else connection.addRequestProperty(header.getKey(), value);
                        first = false;
                    }
                }
                byte[] body = request.dataToSend();
                if (body != null) {
                    connection.setDoOutput(true);
                    try (OutputStream output = connection.getOutputStream()) { output.write(body); }
                }
                int code = connection.getResponseCode();
                if (code == 429) throw new ReCaptchaException("YouTube pide esperar", request.url());
                byte[] answer = all(code >= 400 ? connection.getErrorStream() : connection.getInputStream());
                return new Response(code, connection.getResponseMessage(), connection.getHeaderFields(),
                    new String(answer, StandardCharsets.UTF_8), connection.getURL().toString());
            } finally {
                connection.disconnect();
            }
        }
    }
}
