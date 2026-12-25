package io.github.chengboonrong.agentpulse.link

import com.sun.net.httpserver.HttpServer
import java.net.InetSocketAddress
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotNull
import kotlin.test.assertNull

class PhoneTest {
    private val id = Base64Url.encode(ByteArray(16) { it.toByte() })
    private val key = Base64Url.encode(ByteArray(32) { 1 })
    private val secret = Base64Url.encode(ByteArray(32) { 2 })

    private fun link(relay: String = "https://relay.example/", name: String = "Chris%E2%80%99s%20Mac", extra: String = "") =
        "agentpulse://pair?v=1&r=$relay&id=$id&k=$key&s=$secret&n=$name$extra"

    @Test
    fun parsesALink() {
        val l = PairingLink.parse(link())
        assertEquals("https://relay.example/", l.relay)
        assertEquals("Chris’s Mac", l.macName)
        assertEquals(16, l.id.size)
        // Percent-decoding only: `+` and an encoded `&` stay in the name.
        assertEquals("a+b&c", PairingLink.parse(link(name = "a+b%26c")).macName)
        assertEquals("ok", PairingLink.parse(link("http://localhost:8787", "ok")).macName)
    }

    @Test
    fun refusesABadLink() {
        fun bad(field: String, s: String) =
            assertEquals("invalid link: $field", assertFailsWith<LinkException> { PairingLink.parse(s) }.message)
        bad("url", "https://pair?v=1")
        bad("url", link().replace("//pair?", "//pair/?"))
        bad("r", link("http://relay.example"))
        bad("r", link("https://user@relay.example"))
        bad("r", link("https://relay.example/?q"))
        bad("v", link().replace("v=1", "v=2"))
        bad("id", link().replace("id=$id", "id=${id}AA"))
        bad("s", link(extra = "&s=$secret"))
        bad("n", link(name = "%E2%80%AE%0A%20"))
        bad("url", link(name = "%ZZ"))
    }

    @Test
    fun sanitisesNames() {
        assertEquals("evil", sanitizedName("‮ev​il\n"))
        assertNull(sanitizedName(" ‎\t "))
        assertEquals("x".repeat(64), sanitizedName("x".repeat(70)))
        // A base letter with its combining mark is kept or cut whole.
        assertEquals("x".repeat(63), sanitizedName("x".repeat(63) + "é"))
    }

    @Test
    fun keepsOnlyNewerStates() {
        val dir = Files.createTempDirectory("phone-test").toFile()
        try {
            val phone = PhoneClient(PhoneStore(dir, MemorySecrets()))
            val p = Pairing(id, "https://relay.example", "Mac", key)
            phone.store.add(p, KeyPair.generate(), ByteArray(32))
            fun state(seq: Int, n: Int) = """{"seq":$seq,"type":"state","payload":{"n":$n}}""".toByteArray()

            assertEquals(3L, phone.take(state(3, 1), id)?.downSeq)
            // Not newer: the stored pairing comes back unchanged.
            assertEquals("""{"n":1}""", phone.take(state(3, 2), id)?.lastState)
            assertEquals("""{"n":1}""", phone.take(state(2, 3), id)?.lastState)
            assertNull(phone.take("""{"seq":9,"type":"heartbeat"}""".toByteArray(), id))
            assertNull(phone.take("not json".toByteArray(), id))
            assertEquals("""{"n":4}""", phone.take(state(4, 4), id)?.lastState)
            // A new store over the same file sees the record.
            assertEquals(4L, PhoneStore(dir, MemorySecrets()).pairing(id)?.downSeq)

            phone.store.delete(id)
            assertFailsWith<PhoneException> { phone.take(state(5, 5), id) }
            assertNotNull(dir.listFiles()?.singleOrNull { it.name == "pairings.json" })
        } finally {
            dir.deleteRecursively()
        }
    }
}

class PhoneHttpTest {
    @Test
    fun lifecycleRemovalDoesNotDependOnReadingUp() {
        val requests = mutableListOf<String>()
        val server = HttpServer.create(InetSocketAddress("localhost", 0), 0)
        server.createContext("/") { x ->
            synchronized(requests) { requests += x.requestMethod }
            x.sendResponseHeaders(204, -1)
            x.close()
        }
        server.start()
        val dir = Files.createTempDirectory("phone-delete-test").toFile()
        try {
            val phone = PhoneClient(PhoneStore(dir, MemorySecrets()))
            val pairing = Pairing(
                Base64Url.encode(ByteArray(16)), "http://localhost:${server.address.port}", "Mac",
                Base64Url.encode(KeyPair.generate().publicKey),
            )
            phone.store.add(pairing, KeyPair.generate(), ByteArray(32))
            phone.remove(pairing)
            assertEquals(listOf("DELETE"), requests)
        } finally {
            server.stop(0)
            dir.deleteRecursively()
        }
    }

    @Test
    fun lifecycleRetryAfterRestart() {
        val dir = Files.createTempDirectory("phone-restart-test").toFile()
        val server = HttpServer.create(InetSocketAddress("localhost", 0), 0)
        val requests = mutableListOf<String>()
        val replies = listOf(503, 404, 429, 401, 204)
        server.createContext("/") { x ->
            val status = synchronized(requests) {
                requests += x.requestMethod
                replies.getOrElse(requests.lastIndex) { 500 }
            }
            x.sendResponseHeaders(status, -1)
            x.close()
        }
        server.start()
        try {
            val secrets = MemorySecrets()
            fun restart() = PhoneClient(PhoneStore(dir, secrets))
            val p = Pairing("old", "http://localhost:${server.address.port}", "Mac", "key", lastState = "readable")
            val phone = restart()
            phone.store.add(p, KeyPair.generate(), ByteArray(32))
            phone.remove(p)
            assertNull(secrets.read(p.id))
            assertEquals("[]", dir.resolve("pairings.json").readText())
            assertFailsWith<PhoneException> { phone.fetchDown(p) }
            val other = p.copy(id = "new")
            phone.store.add(other, KeyPair.generate(), ByteArray(32))
            // A 401 after a lost response or simultaneous removal finishes the first job.
            restart().retryDeletions()
            assertEquals(1, requests.size)
            val now = System.currentTimeMillis()
            repeat(4) { restart().retryDeletions(now + (it + 1) * 3_600_000L) }
            assertEquals(false, restart().store.hasPendingRemovals())
            assertEquals(List(4) { "DELETE" }, requests)
            assertEquals(listOf(other), restart().store.pairings())
            // Interrupted after saving the disabled marker, before key removal.
            phone.store.update(other.id) { it.copy(deleting = true) }
            restart().retryDeletions()
            assertEquals(List(5) { "DELETE" }, requests)
            assertNull(secrets.read(other.id))
        } finally {
            server.stop(0)
            dir.deleteRecursively()
        }
    }

    @Test
    fun lifecycleCrashDuringQueueWriteAndBeforeSend() {
        val dir = Files.createTempDirectory("phone-crash-test").toFile()
        try {
            val secrets = MemorySecrets()
            val failing = object : SecretStore by secrets {
                override fun write(account: String, data: ByteArray) {
                    secrets.write(account, data)
                    error("interrupted")
                }
            }
            val p = Pairing("mailbox", "https://relay.example", "Mac", "key", lastState = "readable")
            val store = PhoneStore(dir, secrets)
            store.add(p, KeyPair.generate(), ByteArray(32))
            assertFailsWith<IllegalStateException> { PhoneStore(dir, failing).delete(p.id) }
            val file = dir.resolve("pairings.json").readText()
            assertEquals(false, file.contains("\"mailbox\"") || file.contains("readable") || file.contains("Mac"))
            assertEquals(emptyList(), store.pairings())
            store.retryDeletions()
            assertNull(secrets.read(p.id))
            assertEquals(1, store.dueRemovals(10).size)
            assertEquals(0, PhoneStore(dir, secrets).dueRemovals(20).size)
            assertEquals(1, PhoneStore(dir, secrets).dueRemovals(30_010).size)
            store.finishRemoval(p.id)
            assertEquals(false, store.hasPendingRemovals())
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun lifecycleDeletionSurvivesKeystoreFailure() {
        val dir = Files.createTempDirectory("phone-delete-test").toFile()
        try {
            val secrets = MemorySecrets()
            val failing = object : SecretStore by secrets {
                override fun delete(account: String) = error("unavailable")
            }
            val store = PhoneStore(dir, failing)
            val p = Pairing("test", "https://relay.example", "Mac", Base64Url.encode(KeyPair.generate().publicKey))
            store.add(p, KeyPair.generate(), ByteArray(32))
            assertFailsWith<IllegalStateException> { store.delete(p.id) }
            assertNull(store.pairing(p.id))
            assertEquals("[]", dir.resolve("pairings.json").readText())
            assertEquals(false, secrets.read(p.id)?.size == 64)
            assertFailsWith<PhoneException> { store.keys(p.id) }
            assertNull(store.update(p.id) { it.copy(lastState = "{}") })
            assertFailsWith<IllegalStateException> { store.retryDeletions() }
            store.finishRemoval(p.id)
            assertEquals(0, store.dueRemovals(50_000).size)
            val restarted = PhoneStore(dir, secrets)
            restarted.retryDeletions()
            assertEquals(false, restarted.hasPendingRemovals())
            assertEquals(emptyList(), restarted.pairings())
            assertNull(secrets.read(p.id))
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun retriesA429OnRemoval() {
        val requests = mutableListOf<String>()
        val server = HttpServer.create(InetSocketAddress("localhost", 0), 0)
        server.createContext("/") { x ->
            val route = "${x.requestMethod} ${x.requestURI.path.substringAfter("/v1/pairings/").substringAfter("/", "")}"
            synchronized(requests) { requests += route }
            val status = when {
                route == "DELETE " && requests.count { it == route } == 1 -> 429.also {
                    x.responseHeaders.add("Retry-After", "1")
                }
                else -> 204
            }
            x.sendResponseHeaders(status, -1)
            x.close()
        }
        server.start()
        val dir = Files.createTempDirectory("phone-http-test").toFile()
        try {
            val phone = PhoneClient(PhoneStore(dir, MemorySecrets()))
            val id = ByteArray(16) { 7 }
            val mac = KeyPair.generate()
            val link = "agentpulse://pair?v=1&r=http://localhost:${server.address.port}&id=${Base64Url.encode(id)}" +
                "&k=${Base64Url.encode(mac.publicKey)}&s=${Base64Url.encode(ByteArray(32))}&n=Mac"
            val (_, pairing) = phone.pair(link, "Phone")
            phone.remove(pairing)
            assertEquals(listOf("POST hello", "DELETE "), requests)
            phone.retryDeletions(System.currentTimeMillis() + 60_000)
            assertEquals(listOf("POST hello", "DELETE ", "DELETE "), requests)
            assertEquals(emptyList(), phone.store.pairings())
        } finally {
            server.stop(0)
            dir.deleteRecursively()
        }
    }
}

/** Secrets in memory only. */
class MemorySecrets : SecretStore {
    private val items = mutableMapOf<String, ByteArray>()
    override fun read(account: String) = synchronized(items) { items[account] }
    override fun write(account: String, data: ByteArray) = synchronized(items) { items[account] = data }
    override fun delete(account: String) {
        synchronized(items) { items.remove(account) }
    }
}
