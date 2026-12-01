package com.xlqy.mobile

import android.content.res.AssetFileDescriptor
import android.content.res.AssetManager
import android.net.Uri
import android.util.Log
import android.webkit.WebResourceResponse
import java.io.ByteArrayInputStream
import java.io.FileInputStream
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.channels.FileChannel
import java.nio.charset.StandardCharsets

/**
 * Local APK asset pack reader + WebView interceptor (seeded from the v0814 shell;
 * reworked in M4, docs/mobile-redesign.md §6.5-§6.6).
 *
 * Reads `assets/xlqy-assets.idx` (XLPK v1) once and serves the bundled map packs
 * (mobile atlas pages, FlatBuffers art table, typed map frames, nav digests) by
 * positional FileChannel reads from uncompressed APK shards.
 *
 * Origin: the app is served from the WebViewAssetLoader origin
 * `https://appassets.androidplatform.net` (owner decision 5, 2026-11-29). It never
 * impersonates a production web host; the server accepts this origin through its
 * ops-configured `XLQY_WEB_ORIGINS`.
 *
 * No JSON is ever served (xlqy-game/AGENTS.md): JSON pack entries fail closed with 404.
 */
class XlqyAssetPack(private val assets: AssetManager) {

    data class PackEntry(
        val shardId: Int,
        val offset: Long,
        val length: Int,
        val mimeCode: Int,
    )

    private data class OpenShard(
        val afd: AssetFileDescriptor,
        val stream: FileInputStream,
        val channel: FileChannel,
        val baseOffset: Long,
    )

    private val index: HashMap<String, PackEntry> = HashMap(32768)
    private val shards: Array<OpenShard?>
    val entryCount: Int get() = index.size

    init {
        val rawIdx = assets.open("xlqy-assets.idx").use { it.readBytes() }
        val buf = ByteBuffer.wrap(rawIdx).order(ByteOrder.LITTLE_ENDIAN)
        val magic = ByteArray(4)
        buf.get(magic)
        val magicStr = String(magic, StandardCharsets.US_ASCII)
        require(magicStr == "XLPK") { "Invalid xlqy-assets.idx magic: $magicStr" }
        val version = buf.int
        require(version == 1) { "Unsupported xlqy-assets.idx version: $version" }
        val shardCount = buf.int
        val count = buf.int

        for (i in 0 until count) {
            val pathLen = buf.short.toInt() and 0xFFFF
            val pathBytes = ByteArray(pathLen)
            buf.get(pathBytes)
            val path = String(pathBytes, StandardCharsets.UTF_8)
            val shardId = buf.short.toInt() and 0xFFFF
            val offset = buf.long
            val length = buf.int
            val mimeCode = buf.get().toInt() and 0xFF
            index[path] = PackEntry(shardId, offset, length, mimeCode)
        }

        shards = arrayOfNulls(shardCount)
        for (sid in 0 until shardCount) {
            val afd = assets.openFd("xlqy-assets-$sid.pack")
            val fis = FileInputStream(afd.fileDescriptor)
            shards[sid] = OpenShard(afd, fis, fis.channel, afd.startOffset)
        }
        Log.i(TAG, "Loaded $count offline game assets across $shardCount uncompressed APK shard(s)")
    }

    fun intercept(uri: Uri): WebResourceResponse? {
        if (uri.host != APP_HOST) return null
        val rawPath = uri.encodedPath ?: "/"
        val decoded = (Uri.decode(rawPath) ?: rawPath).trimStart('/')

        // 1. Offline original game assets (/static/*, /nav/*, plus legacy /assets/tiles/* safety fallback)
        val packKey = when {
            decoded.startsWith("static/") || decoded.startsWith("nav/") -> decoded
            decoded.startsWith("assets/tiles/") || decoded.startsWith("assets/img/") ->
                "static/${decoded.removePrefix("assets/")}"
            else -> null
        }
        if (packKey != null) {
            val entry = index[packKey] ?: return notFoundResponse()
            if (entry.mimeCode == MIME_JSON_RETIRED) return notFoundResponse()
            val shard = shards.getOrNull(entry.shardId) ?: return notFoundResponse()
            val stream = PositionalSliceInputStream(
                channel = shard.channel,
                startPos = shard.baseOffset + entry.offset,
                length = entry.length,
            )
            return WebResourceResponse(
                mimeForCode(entry.mimeCode),
                null,
                200,
                "OK",
                IMMUTABLE_HEADERS,
                stream,
            )
        }

        // 2. Web UI bundle (/index.html, /assets/*.js|css|wasm) from APK assets/web/
        val webRel = if (decoded.isEmpty() || decoded == "/") "index.html" else decoded
        if (isJsonPath(webRel)) return notFoundResponse()
        return try {
            val stream = assets.open("web/$webRel")
            WebResourceResponse(
                mimeForWebPath(webRel),
                if (webRel.endsWith(".html") || webRel.endsWith(".js") || webRel.endsWith(".css")) "utf-8" else null,
                200,
                "OK",
                WEB_HEADERS,
                stream,
            )
        } catch (_: Exception) {
            notFoundResponse()
        }
    }

    private fun isJsonPath(path: String): Boolean = path.endsWith(".json") || path.endsWith(".jsonp")

    fun close() {
        for (i in shards.indices) {
            val sh = shards[i] ?: continue
            runCatching { sh.stream.close() }
            runCatching { sh.afd.close() }
            shards[i] = null
        }
    }

    private fun notFoundResponse(): WebResourceResponse =
        WebResourceResponse("text/plain", "utf-8", 404, "Not Found", WEB_HEADERS, ByteArrayInputStream(ByteArray(0)))

    /** Thread-safe positional pread(2) InputStream over a shared FileChannel slice. */
    private class PositionalSliceInputStream(
        private val channel: FileChannel,
        private val startPos: Long,
        length: Int,
    ) : InputStream() {
        private var cursor = startPos
        private var remaining = length
        private val oneByte = ByteArray(1)

        override fun read(): Int {
            val n = read(oneByte, 0, 1)
            return if (n == -1) -1 else (oneByte[0].toInt() and 0xFF)
        }

        override fun read(b: ByteArray, off: Int, len: Int): Int {
            if (remaining <= 0) return -1
            val toRead = minOf(len, remaining)
            val bb = ByteBuffer.wrap(b, off, toRead)
            val n = channel.read(bb, cursor)
            if (n <= 0) return -1
            cursor += n
            remaining -= n
            return n
        }

        override fun available(): Int = remaining
    }

    companion object {
        const val TAG = "XlqyAssetPack"
        // androidx.webkit WebViewAssetLoader's default domain; adopted in M4.
        const val APP_HOST = "appassets.androidplatform.net"
        const val APP_ORIGIN = "https://$APP_HOST"

        // XLPK v1 mime code 4 was JSON; the mobile packs never contain it.
        private const val MIME_JSON_RETIRED = 4

        private val WEB_HEADERS = mapOf(
            "Access-Control-Allow-Origin" to "*",
            "Cache-Control" to "no-cache",
        )

        private val IMMUTABLE_HEADERS = mapOf(
            "Access-Control-Allow-Origin" to "*",
            "Cache-Control" to "public, max-age=31536000, immutable",
        )

        private fun mimeForCode(code: Int): String = when (code) {
            1 -> "image/webp"
            2 -> "image/png"
            3 -> "image/jpeg"
            5 -> "audio/mpeg"
            6 -> "audio/wav"
            else -> "application/octet-stream"
        }

        private fun mimeForWebPath(path: String): String = when {
            path.endsWith(".html") -> "text/html"
            path.endsWith(".js") || path.endsWith(".mjs") -> "application/javascript"
            path.endsWith(".css") -> "text/css"
            path.endsWith(".wasm") -> "application/wasm"
            path.endsWith(".svg") -> "image/svg+xml"
            path.endsWith(".png") -> "image/png"
            path.endsWith(".webp") -> "image/webp"
            else -> "application/octet-stream"
        }
    }
}
