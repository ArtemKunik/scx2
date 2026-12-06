package com.scx2.amp

import android.content.Context
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbEndpoint
import android.hardware.usb.UsbInterface
import android.hardware.usb.UsbManager
import java.io.Closeable
import java.util.concurrent.atomic.AtomicBoolean

/**
 * USB Host HID transport for the Super Champ X2.
 *
 * The Rust core owns every frame and parser; this class only moves 64-byte
 * interrupt reports between Android's [UsbManager] and the view model.
 */
class AmpUsb(
    private val manager: UsbManager,
    private val onReport: (ByteArray) -> Unit,
    private val onLinkChanged: (Boolean) -> Unit,
) : Closeable {

    private var connection: UsbDeviceConnection? = null
    private var usbInterface: UsbInterface? = null
    private var inEndpoint: UsbEndpoint? = null
    private var outEndpoint: UsbEndpoint? = null
    private val running = AtomicBoolean(false)
    private val writeLock = Any()
    private var reader: Thread? = null
    var device: UsbDevice? = null
        private set

    val isOpen: Boolean
        get() = connection != null && inEndpoint != null && outEndpoint != null

    fun findAmp(): UsbDevice? =
        manager.deviceList.values.firstOrNull {
            it.vendorId == VENDOR_ID && it.productId == PRODUCT_ID
        }

    fun hasPermission(device: UsbDevice): Boolean = manager.hasPermission(device)

    /**
     * Claims the HID interface and starts the report reader.
     * Returns null on success, or a human-readable failure.
     */
    fun open(device: UsbDevice): String? {
        close()
        val conn = manager.openDevice(device) ?: return "Could not open the USB device (permission revoked?)"

        val iface = (0 until device.interfaceCount)
            .map { device.getInterface(it) }
            .firstOrNull { it.interfaceClass == UsbConstants.USB_CLASS_HID }
            ?: run {
                conn.close()
                return "The amp has no HID interface"
            }

        var input: UsbEndpoint? = null
        var output: UsbEndpoint? = null
        for (i in 0 until iface.endpointCount) {
            val endpoint = iface.getEndpoint(i)
            if (endpoint.type != UsbConstants.USB_ENDPOINT_XFER_INT) continue
            if (endpoint.direction == UsbConstants.USB_DIR_IN) input = endpoint
            if (endpoint.direction == UsbConstants.USB_DIR_OUT) output = endpoint
        }
        if (input == null || output == null) {
            conn.close()
            return "The amp's HID interface is missing an interrupt endpoint"
        }

        // Ignore setInterface failures: some Android builds refuse it before
        // claim, but claimInterface(force = true) still takes the interface.
        runCatching { conn.setInterface(iface) }
        if (!conn.claimInterface(iface, true)) {
            conn.close()
            return "Could not claim the amp's HID interface (another app may be using it)"
        }

        connection = conn
        usbInterface = iface
        inEndpoint = input
        outEndpoint = output
        this.device = device
        running.set(true)

        reader = Thread({ readLoop(conn, input) }, "scx2-usb-reader").apply {
            isDaemon = true
            start()
        }
        onLinkChanged(true)
        return null
    }

    private fun readLoop(conn: UsbDeviceConnection, endpoint: UsbEndpoint) {
        val buffer = ByteArray(REPORT_SIZE)
        while (running.get()) {
            val read = try {
                conn.bulkTransfer(endpoint, buffer, buffer.size, 250)
            } catch (_: Exception) {
                -1
            }
            if (read > 0) {
                val report = ByteArray(REPORT_SIZE)
                buffer.copyInto(report, endIndex = minOf(read, REPORT_SIZE))
                try {
                    onReport(report)
                } catch (_: Throwable) {
                    // A parser error must never kill the reader.
                }
            }
        }
    }

    /** Sends one 64-byte report. Returns false when the amp is not open. */
    fun write(frame: ByteArray): Boolean {
        val conn = connection ?: return false
        val endpoint = outEndpoint ?: return false
        val report = if (frame.size == REPORT_SIZE) frame else ByteArray(REPORT_SIZE).also {
            frame.copyInto(it, endIndex = minOf(frame.size, REPORT_SIZE))
        }
        synchronized(writeLock) {
            return try {
                conn.bulkTransfer(endpoint, report, report.size, 1000) == report.size
            } catch (_: Exception) {
                false
            }
        }
    }

    override fun close() {
        running.set(false)
        reader?.interrupt()
        reader = null
        runCatching {
            val conn = connection ?: return@runCatching
            usbInterface?.let { conn.releaseInterface(it) }
        }
        runCatching { connection?.close() }
        connection = null
        usbInterface = null
        inEndpoint = null
        outEndpoint = null
        device = null
        onLinkChanged(false)
    }

    companion object {
        const val VENDOR_ID = 0x1ED8
        const val PRODUCT_ID = 0x000E
        const val REPORT_SIZE = 64

        fun from(context: Context): UsbManager =
            context.getSystemService(Context.USB_SERVICE) as UsbManager
    }
}
