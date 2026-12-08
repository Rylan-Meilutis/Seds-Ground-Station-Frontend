package com.ubseds.gs26.wear

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.util.Log
import androidx.core.content.edit
import com.ubseds.gs26.wear.core.ActionResult
import com.ubseds.gs26.wear.core.ActionsLock
import com.ubseds.gs26.wear.core.commandGate
import com.ubseds.gs26.wear.core.Direct
import com.ubseds.gs26.wear.core.DirectProvision
import com.ubseds.gs26.wear.core.Protocol
import com.ubseds.gs26.wear.core.Snapshot
import com.ubseds.gs26.wear.core.StationTls
import com.ubseds.gs26.wear.core.StationTrust
import com.ubseds.gs26.wear.core.TileFetchOutcome
import com.ubseds.gs26.wear.core.TileSource
import com.ubseds.gs26.wear.core.actionOutcome
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.withContext
import java.io.IOException
import java.net.HttpURLConnection
import java.net.SocketTimeoutException
import java.net.URL
import java.net.UnknownHostException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLException

/**
 * The watch's own connection to the station, used while the phone app is in
 * the background or out of reach. The phone provisions the station address
 * and a scoped watch token over the Data Layer; the token is stored only
 * encrypted with an Android Keystore key. Polls `GET /api/watch/status`
 * with plain HTTP requests while the app is in front and the phone's data
 * is not fresh, and sends page actions to the ordinary `POST /api/command`
 * with the token, so the station's authorization and admission apply
 * exactly as for the phone.
 */
class DirectLink private constructor(context: Context) {
    data class State(
        val provision: DirectProvision? = null,
        val snapshot: Snapshot? = null,
        val receivedAtMs: Long = 0,
        val error: String? = null,
        val polling: Boolean = false,
    ) {
        val configured: Boolean get() = provision?.configured == true
    }

    private val app = context.applicationContext
    private val prefs = app.getSharedPreferences("gs26_direct", Context.MODE_PRIVATE)
    private val tokens = TokenStore(app)
    private val _state = MutableStateFlow(load())
    val state: StateFlow<State> = _state.asStateFlow()

    /**
     * The watch's Actions lock (core `ActionsLock`): locked on every launch,
     * held in memory only (never stored or synced). Locked: [send] refuses
     * every command but Abort (core `commandGate`); this is the only way a command
     * leaves the watch. Locks again by itself 60 s after the unlock and when
     * the app leaves the screen ([lockActions] from `MainActivity.onStop`).
     */
    private val actionsLock = ActionsLock()
    private val _actionsUnlocked = MutableStateFlow(false)
    val actionsUnlocked: StateFlow<Boolean> = _actionsUnlocked.asStateFlow()
    private val main = Handler(Looper.getMainLooper())
    private val relock = Runnable { lockActions() }

    init {
        // An earlier build stored an Actions on/off switch; nothing reads it now.
        app.getSharedPreferences("gs26_watch_local", Context.MODE_PRIVATE).edit { remove(ActionsLock.LEGACY_STORAGE_KEY) }
    }

    /** After the user confirmed "Unlock actions?" (the lock glyph or a locked button). */
    fun unlockActions() {
        actionsLock.unlock(SystemClock.elapsedRealtime())
        _actionsUnlocked.value = true
        main.removeCallbacks(relock)
        main.postDelayed(relock, ActionsLock.RELOCK_AFTER_MS)
    }

    /** The lock glyph tapped while unlocked, the app left the screen, or 60 s passed. */
    fun lockActions() {
        main.removeCallbacks(relock)
        actionsLock.lock()
        _actionsUnlocked.value = false
    }

    private fun load(): State {
        val stored = prefs.getString(KEY_PROVISION, null)?.let {
            runCatching { Protocol.json.decodeFromString(DirectProvision.serializer(), it) }.getOrNull()
        } ?: return State()
        val withToken = stored.copy(token = tokens.read())
        return State(provision = withToken.takeIf { it.configured })
    }

    /** `seq` of the provisioning applied last (also a disabled one). */
    @Volatile private var appliedSeq: Long? =
        prefs.getLong(KEY_SEQ, -1L).takeIf { it >= 0 }

    /** The station refused the held provisioning: any provisioning replaces it. */
    @Volatile private var heldRefused = false

    /** The last `direct_rejected` sent: reason, provisioning seq, when. */
    private var lastRejection: Triple<String, Long?, Long>? = null

    /**
     * Tells the phone the station refused the direct link (PhoneLink sends
     * `direct_rejected`; the phone resends its provisioning or issues a new token).
     */
    @Volatile var onRejected: ((reason: String, seq: Long?) -> Unit)? = null

    /** Provisioning from the phone (`type: direct`). */
    fun apply(json: String) {
        val next = DirectProvision.parse(json) ?: return
        // An older copy arriving late would bring back a token the station already replaced.
        if (!next.supersedes(appliedSeq, heldRefused)) {
            Log.i(TAG, "direct-link provisioning ${next.seq} ignored: older than $appliedSeq")
            return
        }
        next.seq?.let { seq ->
            appliedSeq = seq
            prefs.edit { putLong(KEY_SEQ, seq) }
        }
        heldRefused = false
        if (next.configured) tokens.write(next.token!!) else tokens.clear()
        prefs.edit { putString(KEY_PROVISION, Protocol.json.encodeToString(DirectProvision.serializer(), next.copy(token = null))) }
        _state.update { old ->
            val sameStation = old.provision?.base == next.base && next.configured
            State(
                provision = next.takeIf { it.configured },
                snapshot = if (sameStation) old.snapshot else null,
                receivedAtMs = if (sameStation) old.receivedAtMs else 0,
            )
        }
    }

    fun setPolling(polling: Boolean) = _state.update { it.copy(polling = polling) }

    /** One status request; the caller decides when (core `Direct.shouldPoll`). */
    suspend fun poll(url: String) {
        val p = _state.value.provision ?: return
        val token = p.token ?: return
        setPolling(true)
        val result = withContext(Dispatchers.IO) { request("GET", url, token, null, p) }
        Direct.rejection(result.status, result.certificateRefused)?.let { noteRefused(it, p.seq) }
        val snap = result.body?.takeIf { result.status == 200 }?.let(Protocol::parseSnapshot)
        _state.update { old ->
            when {
                result.error != null -> old.copy(error = result.error)
                result.status == 401 -> old.copy(error = "watch token not accepted")
                result.status != 200 -> old.copy(error = "HTTP ${result.status}")
                snap == null -> old.copy(error = "unreadable reply")
                else -> old.copy(
                    snapshot = snap.station?.let { st ->
                        if (st.address.isEmpty()) snap.copy(station = st.copy(address = p.address)) else snap
                    } ?: snap,
                    receivedAtMs = System.currentTimeMillis(),
                    error = null,
                )
            }
        }
    }

    /**
     * Sends one page action after the on-watch confirmation; never retried.
     * [abort]: the action is Abort, which the Actions lock never holds back.
     */
    suspend fun send(cmd: String, abort: Boolean): ActionResult {
        // The watch's Actions lock is locked: nothing but Abort leaves the watch.
        commandGate(actionsLock.isUnlocked(SystemClock.elapsedRealtime()), abort)?.let { return it }
        val p = _state.value.provision
        val token = p?.token
        if (p == null || !p.configured || token == null) {
            return ActionResult(com.ubseds.gs26.wear.core.ActionOutcome.REFUSED, "Refused: the direct link is not set up on the phone.")
        }
        val result = withContext(Dispatchers.IO) { request("POST", Direct.commandUrl(p.base), token, Direct.commandBody(cmd), p) }
        return actionOutcome(result.status, result.body.orEmpty(), result.error)
    }

    /**
     * One map tile from the station's tile endpoint (`GET /tiles/{z}/{x}/{y}.jpg`)
     * at [source] (core [TileSource]: the provisioned base with the watch
     * token, or the phone's station base without one; the station serves
     * tiles without a login). The bytes (null when there are none) and the
     * answer (core [TileFetchOutcome]) for the map's "No map tiles: ..." line.
     */
    suspend fun fetchTile(key: String, source: TileSource): Pair<ByteArray?, TileFetchOutcome> {
        val url = source.url(key) ?: return null to TileFetchOutcome.Failed("bad tile key")
        return withContext(Dispatchers.IO) {
            var conn: HttpURLConnection? = null
            try {
                conn = (URL(url).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 5_000
                    readTimeout = 8_000
                    source.token?.let { setRequestProperty("Authorization", "Bearer $it") }
                    setRequestProperty("Accept", "image/jpeg")
                    // The phone's trust for this station (pinned certificate,
                    // else a skip for that host only); other hosts as usual.
                    if (this is HttpsURLConnection) applyStationTrust(this, source.trust)
                }
                val status = conn.responseCode
                if (status != 200) return@withContext null to TileFetchOutcome.of(status, 0, null)
                val bytes = conn.inputStream.use { input ->
                    val out = java.io.ByteArrayOutputStream()
                    val buf = ByteArray(16 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                        if (out.size() > MAX_TILE_BYTES) break
                    }
                    out.toByteArray()
                }
                val outcome = TileFetchOutcome.of(status, bytes.size, null)
                (if (outcome == TileFetchOutcome.Tile) bytes else null) to outcome
            } catch (e: SocketTimeoutException) {
                null to TileFetchOutcome.Failed("timed out")
            } catch (e: UnknownHostException) {
                null to TileFetchOutcome.Failed("host not found")
            } catch (e: SSLException) {
                Log.w(TAG, "station certificate not trusted for tiles: ${e.message}")
                null to TileFetchOutcome.of(null, 0, "TLS certificate not trusted", untrusted = true)
            } catch (e: IOException) {
                null to TileFetchOutcome.Failed(e.message ?: "network error")
            } catch (e: RuntimeException) {
                Log.w(TAG, "tile request failed", e)
                null to TileFetchOutcome.Failed(e.message ?: "request failed")
            } finally {
                conn?.disconnect()
            }
        }
    }

    /**
     * The station refused the direct link: tell the phone once per
     * provisioning and reason, at most every [Direct.REJECTED_MIN_INTERVAL_MS].
     */
    private fun noteRefused(reason: String, seq: Long?) {
        heldRefused = true
        val now = System.currentTimeMillis()
        val last = lastRejection
        if (last != null && ((last.first == reason && last.second == seq) || now - last.third < Direct.REJECTED_MIN_INTERVAL_MS)) return
        lastRejection = Triple(reason, seq, now)
        Log.w(TAG, "station refused the direct link ($reason); asking the phone")
        onRejected?.invoke(reason, seq)
    }

    private data class Reply(val status: Int?, val body: String?, val error: String?, val certificateRefused: Boolean = false)

    private fun request(method: String, url: String, token: String, body: String?, p: DirectProvision): Reply {
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(url).openConnection() as HttpURLConnection).apply {
                requestMethod = method
                connectTimeout = 6_000
                readTimeout = 8_000
                useCaches = false
                setRequestProperty("Authorization", "Bearer $token")
                setRequestProperty("Accept", "application/json")
                // The pinned station certificate (else the phone's skip) for this station only.
                if (this is HttpsURLConnection) applyStationTrust(this, p.trust)
                if (body != null) {
                    doOutput = true
                    setRequestProperty("Content-Type", "application/json")
                    outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
                }
            }
            val status = conn.responseCode
            val stream = if (status in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader()?.use { it.readText().take(Protocol.MAX_MESSAGE_BYTES) }.orEmpty()
            Reply(status, text, null)
        } catch (e: SocketTimeoutException) {
            Reply(null, null, "timed out")
        } catch (e: UnknownHostException) {
            Reply(null, null, "host not found")
        } catch (e: SSLException) {
            if (isPinRefusal(e)) {
                Reply(null, null, "TLS certificate not the one the phone trusts", certificateRefused = true)
            } else {
                Reply(null, null, "TLS certificate not trusted")
            }
        } catch (e: IOException) {
            Reply(null, null, e.message ?: "network error")
        } catch (e: RuntimeException) {
            Log.w(TAG, "direct request failed", e)
            Reply(null, null, e.message ?: "request failed")
        } finally {
            conn?.disconnect()
        }
    }

    /**
     * Applies the phone's trust for one station (core [StationTrust],
     * docs/watch-companion.md "Station trust") to a connection to that host
     * and port only: with a pinned SHA-256 only the certificate whose leaf
     * hash matches is accepted (any other is refused, even one the system
     * trusts); with a skip (the phone skips verification there and knows no
     * fingerprint) any certificate of that host. Any other connection keeps
     * the system's verification: nothing is changed globally.
     */
    @SuppressLint("CustomX509TrustManager", "BadHostnameVerifier")
    private fun applyStationTrust(conn: HttpsURLConnection, rule: StationTrust?) {
        rule ?: return
        val host = conn.url.host.lowercase()
        val port = conn.url.port.takeIf { it > 0 } ?: conn.url.defaultPort
        if (host != rule.host || port != rule.port) return
        val pinning = StationTls.trustManager(rule, host, port, StationTls.systemTrustManager())
        val ctx = SSLContext.getInstance("TLS").apply { init(null, arrayOf(pinning), null) }
        conn.sslSocketFactory = ctx.socketFactory
        // The certificate was accepted for exactly this host (pinned or the
        // phone's skip); a self-signed one need not name it.
        conn.hostnameVerifier = StationTls.hostnameVerifier(host)
    }

    /** The handshake failed because [applyStationTrust] refused a certificate that is not the pinned one. */
    private fun isPinRefusal(e: Throwable): Boolean =
        generateSequence(e) { it.cause }.take(8).any { it.message?.contains(StationTls.PIN_REFUSED) == true }

    companion object {
        private const val TAG = "GsDirectLink"
        private const val KEY_PROVISION = "provision_json"
        private const val KEY_SEQ = "provision_seq"
        private const val MAX_TILE_BYTES = 512 * 1024

        @SuppressLint("StaticFieldLeak")
        @Volatile private var instance: DirectLink? = null
        fun get(context: Context): DirectLink =
            instance ?: synchronized(this) { instance ?: DirectLink(context).also { instance = it } }
    }
}

/** The watch token, encrypted with a non-exportable Android Keystore key. */
private class TokenStore(context: Context) {
    private val prefs = context.getSharedPreferences("gs26_direct_token", Context.MODE_PRIVATE)

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    fun write(token: String) = runCatching {
        val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key()) }
        val sealed = cipher.iv + cipher.doFinal(token.toByteArray(Charsets.UTF_8))
        prefs.edit { putString(KEY, Base64.encodeToString(sealed, Base64.NO_WRAP)) }
    }.onFailure { Log.w("GsTokenStore", "could not store the watch token", it) }

    fun read(): String? = runCatching {
        val sealed = Base64.decode(prefs.getString(KEY, null) ?: return null, Base64.NO_WRAP)
        val cipher = Cipher.getInstance(TRANSFORMATION).apply {
            init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, sealed.copyOfRange(0, IV_BYTES)))
        }
        String(cipher.doFinal(sealed.copyOfRange(IV_BYTES, sealed.size)), Charsets.UTF_8)
    }.getOrNull()

    fun clear() = prefs.edit { remove(KEY) }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "gs26_watch_token"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_BYTES = 12
        const val KEY = "token"
    }
}
