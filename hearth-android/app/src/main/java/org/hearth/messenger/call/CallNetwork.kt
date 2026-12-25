package org.hearth.messenger.call

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import java.net.InetAddress
import java.net.Socket
import java.util.Collections
import java.util.WeakHashMap
import javax.net.SocketFactory

/** The network the phone uses changed (wifi to mobile data, another wifi) or came back. [moved] may be called on any thread. */
class CallNetwork(context: Context, private val moved: () -> Unit) {
    private val manager = context.getSystemService(ConnectivityManager::class.java)
    private var current: Network? = null
    private var known = false
    private val callback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            val change = synchronized(this@CallNetwork) { (known && network != current).also { current = network; known = true } }
            if (change) moved()
        }
        override fun onLost(network: Network) { synchronized(this@CallNetwork) { if (network == current) current = null } }
    }

    fun start() { runCatching { manager.registerDefaultNetworkCallback(callback) } }
    fun stop() { runCatching { manager.unregisterNetworkCallback(callback) } }
}

/**
 * Keeps the call's sockets, so they can be closed when the network under them is gone. LiveKit repairs a call as soon as its socket closes, but a
 * socket on a network that went away can look fine for a long time, and LiveKit's own watch misses a move where the new network is up before
 * the old one is lost, which is what a phone leaving wifi does.
 */
class CallSockets : SocketFactory() {
    private val open: MutableSet<Socket> = Collections.synchronizedSet(Collections.newSetFromMap(WeakHashMap()))

    fun closeAll() {
        val all = synchronized(open) { open.toList().also { open.clear() } }
        for (s in all) runCatching { s.close() }
    }

    private fun kept(s: Socket) = s.also { open.add(it) }
    override fun createSocket(): Socket = kept(Socket())
    override fun createSocket(host: String?, port: Int): Socket = kept(Socket(host, port))
    override fun createSocket(host: String?, port: Int, localHost: InetAddress?, localPort: Int): Socket = kept(Socket(host, port, localHost, localPort))
    override fun createSocket(host: InetAddress?, port: Int): Socket = kept(Socket(host, port))
    override fun createSocket(address: InetAddress?, port: Int, localAddress: InetAddress?, localPort: Int): Socket = kept(Socket(address, port, localAddress, localPort))
}
