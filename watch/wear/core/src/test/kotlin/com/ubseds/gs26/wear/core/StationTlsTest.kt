package com.ubseds.gs26.wear.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.security.cert.CertificateException
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import javax.net.ssl.X509TrustManager

/**
 * The Wear direct link's TLS with the jupiter test station's real
 * certificate (self-signed, CN "GroundStation / RRLS", names
 * 10.210.155.79, groundstation.local, ... but not "jupiter"), reached as
 * `https://jupiter:3443`: a pin match is the whole decision, whatever
 * names the certificate carries; anything else is refused.
 */
class StationTlsTest {
    private val cert: X509Certificate = javaClass.getResourceAsStream("/jupiter-station-cert.pem")!!.use {
        CertificateFactory.getInstance("X.509").generateCertificate(it) as X509Certificate
    }
    private val pin = "0c7ebdafc7607ca5a3aa37133d45158a6d1637ffdab838f1a740e1269f639c47"
    private val other = "cd093dc500ff11cb6e30f6f85f3e8193fd36aca11aa38eb9f5fb72eee1995a6b"

    /** A system trust manager that refuses everything: the CA path is never what accepts. */
    private val refusingSystem = object : X509TrustManager {
        override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) =
            throw CertificateException("system: untrusted")
        override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) =
            throw CertificateException("system: untrusted")
        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }

    private fun accepts(manager: X509TrustManager): Boolean = try {
        manager.checkServerTrusted(arrayOf(cert), "ECDHE_ECDSA")
        true
    } catch (e: CertificateException) {
        false
    }

    @Test
    fun theCertificateDoesNotNameJupiter() {
        assertEquals(pin, StationTls.sha256Hex(cert.encoded))
        val names = cert.subjectAlternativeNames.map { it[1].toString() }
        assertTrue("10.210.155.79" in names)
        assertFalse(names.any { it.equals("jupiter", ignoreCase = true) })
    }

    @Test
    fun pinMatchIsAcceptedForAHostTheCertificateDoesNotName() {
        val rule = StationTrust.of("https://jupiter:3443", pin, skipTls = true)!!
        assertTrue(accepts(StationTls.trustManager(rule, "jupiter", 3443, refusingSystem)))
        assertTrue(StationTls.hostnameVerifier("jupiter").verify("jupiter", null))
        assertTrue(StationTls.hostnameVerifier("jupiter").verify("JUPITER", null))
    }

    @Test
    fun pinMismatchIsRefusedEvenWithTheSkip() {
        val rule = StationTrust.of("https://jupiter:3443", other, skipTls = true)!!
        val manager = StationTls.trustManager(rule, "jupiter", 3443, refusingSystem)
        try {
            manager.checkServerTrusted(arrayOf(cert), "ECDHE_ECDSA")
            fail("a certificate that is not the pinned one must be refused")
        } catch (e: CertificateException) {
            assertTrue(e.message!!.startsWith(StationTls.PIN_REFUSED))
        }
    }

    @Test
    fun theHostnameVerifierCoversOnlyThatHost() {
        assertFalse(StationTls.hostnameVerifier("jupiter").verify("evil.example", null))
    }

    @Test
    fun skipWithoutPinAcceptsThatHostOnly() {
        val rule = StationTrust.of("https://jupiter:3443", null, skipTls = true)!!
        assertTrue(accepts(StationTls.trustManager(rule, "jupiter", 3443, refusingSystem)))
        // Another port of the same host is the system's (which refuses here).
        assertFalse(accepts(StationTls.trustManager(rule, "jupiter", 443, refusingSystem)))
    }
}
