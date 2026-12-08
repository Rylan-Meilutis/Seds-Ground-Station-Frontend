package com.ubseds.gs26.wear.core

import java.security.KeyStore
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager

/**
 * The TLS pieces for one station connection under its [StationTrust] rule
 * (docs/watch-companion.md "Direct link", "Station trust"). With a pin the
 * presented leaf's SHA-256 is the whole decision: a match is accepted
 * whatever names the certificate carries and whoever issued it (a station's
 * self-signed certificate names its IPs and `.local` names, not the name
 * the phone uses, e.g. `jupiter`), any other certificate is refused. With
 * the phone's skip and no pin, any certificate of that host. Any other host
 * keeps the system's verification. The app installs these on one
 * HttpsURLConnection only, never globally.
 */
object StationTls {
    /** Message of the refusal of a certificate that is not the pinned one (the app tells it apart). */
    const val PIN_REFUSED = "not the certificate the phone trusts for"

    /** Lower-case hex SHA-256 of a DER certificate. */
    fun sha256Hex(der: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(der).joinToString("") { "%02x".format(it) }

    /** The system's trust manager (CA verification), for anything the rule leaves to it. */
    fun systemTrustManager(): X509TrustManager =
        TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
            .apply { init(null as KeyStore?) }
            .trustManagers.filterIsInstance<X509TrustManager>().first()

    /** The trust manager for a connection to [host]:[port] under [rule]. */
    fun trustManager(rule: StationTrust, host: String, port: Int, system: X509TrustManager): X509TrustManager =
        object : X509TrustManager {
            override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) =
                system.checkClientTrusted(chain, authType)

            override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) {
                val presented = chain.firstOrNull()?.encoded?.let(::sha256Hex)
                when (rule.decide(host, port, presented)) {
                    TrustDecision.ACCEPT -> Unit
                    TrustDecision.REJECT -> throw CertificateException("$PIN_REFUSED $host")
                    TrustDecision.SYSTEM_DEFAULT -> system.checkServerTrusted(chain, authType)
                }
            }

            override fun getAcceptedIssuers(): Array<X509Certificate> = system.acceptedIssuers
        }

    /**
     * The hostname check for that connection: the certificate was already
     * accepted for exactly this host by [trustManager] (pinned, or the
     * phone's skip), so the names in it do not matter.
     */
    fun hostnameVerifier(host: String): HostnameVerifier =
        HostnameVerifier { name, _ -> name.equals(host, ignoreCase = true) }
}
