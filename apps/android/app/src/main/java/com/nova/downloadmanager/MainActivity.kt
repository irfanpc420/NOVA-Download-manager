package com.nova.downloadmanager

import android.app.DownloadManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.provider.Settings
import android.content.pm.PackageManager
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import java.io.File
import java.util.Locale

private data class TransferRow(
    val id: Long,
    val title: String,
    val status: String,
    val downloaded: Long,
    val total: Long,
    val reason: String?,
    val sourceUrl: String
)

class MainActivity : ComponentActivity() {
    private val manager by lazy { getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager }
    private val notificationPermissionRequest = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        Toast.makeText(this, if (granted) "Notifications enabled." else "Downloads still work; notifications are disabled.", Toast.LENGTH_LONG).show()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= 33 &&
            checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            notificationPermissionRequest.launch(android.Manifest.permission.POST_NOTIFICATIONS)
        }
        val shared = if (intent?.action == Intent.ACTION_SEND) intent.getStringExtra(Intent.EXTRA_TEXT).orEmpty() else ""
        setContent { NovaScreen(shared) }
    }

    @Composable
    private fun NovaScreen(sharedUrl: String) {
        var url by remember { mutableStateOf(sharedUrl) }
        var rows by remember { mutableStateOf(emptyList<TransferRow>()) }
        var message by remember { mutableStateOf("Downloads stay on this device.") }
        var showCapabilities by remember { mutableStateOf(false) }

        LaunchedEffect(Unit) {
            while (true) {
                rows = queryDownloads()
                delay(900)
            }
        }

        MaterialTheme(colorScheme = darkColorScheme(
            primary = Color(0xFF7DAAFF),
            background = Color(0xFF090D16),
            surface = Color(0xFF111B2B)
        )) {
            Surface(Modifier.fillMaxSize(), color = Color(0xFF090D16)) {
                Column(Modifier.fillMaxSize().padding(20.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(42.dp).background(Color(0xFF426FE0), RoundedCornerShape(13.dp)), contentAlignment = Alignment.Center) {
                            Text("N", color = Color.White, fontSize = 23.sp, fontWeight = FontWeight.Bold)
                        }
                        Spacer(Modifier.width(12.dp))
                        Column {
                            Text("NOVA", color = Color.White, fontSize = 19.sp, fontWeight = FontWeight.Bold, letterSpacing = 2.sp)
                            Text("DOWNLOAD MANAGER", color = Color(0xFF8B9CB8), fontSize = 9.sp, letterSpacing = 1.5.sp)
                        }
                        Spacer(Modifier.weight(1f))
                        TextButton(onClick = { showCapabilities = !showCapabilities }) { Text("Device", color = Color(0xFF9DBBEE)) }
                    }
                    Spacer(Modifier.height(28.dp))
                    Text("Your downloads.", color = Color.White, fontSize = 27.sp, fontWeight = FontWeight.Bold)
                    Text("Reliable transfers, under your control.", color = Color(0xFF9AAAC4), fontSize = 13.sp)
                    Spacer(Modifier.height(20.dp))
                    OutlinedTextField(
                        value = url,
                        onValueChange = { url = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("HTTP or HTTPS URL") },
                        singleLine = true,
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedTextColor = Color.White,
                            unfocusedTextColor = Color.White,
                            focusedBorderColor = Color(0xFF7DAAFF),
                            unfocusedBorderColor = Color(0xFF35445E),
                            focusedLabelColor = Color(0xFF7DAAFF),
                            unfocusedLabelColor = Color(0xFF8292AA)
                        )
                    )
                    Spacer(Modifier.height(10.dp))
                    Button(
                        onClick = {
                            val clean = url.trim()
                            if (!clean.startsWith("https://") && !clean.startsWith("http://")) {
                                message = "Only HTTP and HTTPS links are supported."
                            } else {
                                try {
                                    val uri = Uri.parse(clean)
                                    val fileName = sanitizeFileName(
                                        uri.lastPathSegment?.takeIf { it.isNotBlank() } ?: "nova-download"
                                    )
                                    val request = DownloadManager.Request(uri)
                                        .setTitle(fileName)
                                        .setDescription("NOVA Download Manager")
                                        .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                                        .setAllowedOverMetered(true)
                                        .setAllowedOverRoaming(false)
                                        .setDestinationInExternalFilesDir(this@MainActivity, Environment.DIRECTORY_DOWNLOADS, fileName)
                                    manager.enqueue(request)
                                    url = ""
                                    message = "Download added to Android's download service."
                                } catch (e: Exception) {
                                    message = e.message ?: "Could not queue this URL."
                                }
                            }
                        },
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(10.dp)
                    ) { Text("Add download") }
                    Spacer(Modifier.height(10.dp))
                    Text(message, color = Color(0xFF8FA3C2), fontSize = 11.sp)
                    if (showCapabilities) {
                        Spacer(Modifier.height(12.dp))
                        CapabilityPanel()
                    }
                    Spacer(Modifier.height(22.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Recent downloads", color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 16.sp)
                        Spacer(Modifier.weight(1f))
                        Text("${rows.size} ITEMS", color = Color(0xFF8295B4), fontSize = 10.sp)
                    }
                    Spacer(Modifier.height(8.dp))
                    if (rows.isEmpty()) {
                        Box(Modifier.fillMaxWidth().weight(1f), contentAlignment = Alignment.Center) {
                            Text("No downloads yet", color = Color(0xFF8292AA))
                        }
                    } else {
                        LazyColumn(verticalArrangement = Arrangement.spacedBy(9.dp), modifier = Modifier.weight(1f)) {
                            items(rows, key = { it.id }) { row ->
                                Card(colors = CardDefaults.cardColors(containerColor = Color(0xFF111B2B)), shape = RoundedCornerShape(12.dp)) {
                                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                                        Row(verticalAlignment = Alignment.CenterVertically) {
                                            Text(row.title, color = Color.White, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                                            Text(row.status, color = Color(0xFF9DBBEE), fontSize = 11.sp)
                                        }
                                        Spacer(Modifier.height(7.dp))
                                        if (row.total > 0) {
                                            LinearProgressIndicator(
                                                progress = { (row.downloaded.toFloat() / row.total).coerceIn(0f, 1f) },
                                                modifier = Modifier.fillMaxWidth(),
                                                color = Color(0xFF76A8FF),
                                                trackColor = Color(0xFF293A55)
                                            )
                                            Text("${formatBytes(row.downloaded)} / ${formatBytes(row.total)}", color = Color(0xFF91A2BC), fontSize = 10.sp)
                                        } else {
                                            Text(formatBytes(row.downloaded), color = Color(0xFF91A2BC), fontSize = 10.sp)
                                        }
                                        row.reason?.let { Text("Reason: $it", color = Color(0xFFFF9A9A), fontSize = 10.sp) }
                                        if (row.status == "Queued" || row.status == "Downloading" || row.status == "Paused by system") {
                                            TextButton(onClick = {
                                                manager.remove(row.id)
                                                message = "Download cancelled and its temporary data removed."
                                            }) { Text("Cancel download", color = Color(0xFFFF9A9A)) }
                                        } else if (row.status == "Failed") {
                                            TextButton(onClick = {
                                                try {
                                                    // The stored title was sanitized when the
                                                    // download was created, but sanitize again:
                                                    // the title is untrusted data (it came from
                                                    // a URL) and the retry path must never let
                                                    // a separator reach the destination.
                                                    val retryName = sanitizeFileName(row.title)
                                                    val retry = DownloadManager.Request(Uri.parse(row.sourceUrl))
                                                        .setTitle(retryName)
                                                        .setDescription("Retry · NOVA Download Manager")
                                                        .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                                                        .setAllowedOverMetered(true)
                                                        .setAllowedOverRoaming(false)
                                                        .setDestinationInExternalFilesDir(this@MainActivity, Environment.DIRECTORY_DOWNLOADS, retryName)
                                                    manager.enqueue(retry)
                                                    message = "Retry queued."
                                                } catch (e: Exception) { message = e.message ?: "Retry failed." }
                                            }) { Text("Retry", color = Color(0xFF9DBBEE)) }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Text("NOVA 0.1.0 · Native Android download service", color = Color(0xFF62718A), fontSize = 10.sp, modifier = Modifier.padding(top = 12.dp))
                }
            }
        }
    }

    @Composable
    private fun CapabilityPanel() {
        val rootBinary = listOf("/system/bin/su", "/system/xbin/su", "/sbin/su").any { File(it).exists() }
        val notificationGranted = Build.VERSION.SDK_INT < 33 ||
            checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        Column(Modifier.fillMaxWidth().background(Color(0xFF111B2B), RoundedCornerShape(12.dp)).padding(14.dp)) {
            Text("Device capabilities", color = Color.White, fontWeight = FontWeight.SemiBold)
            CapabilityLine("Android API", Build.VERSION.SDK_INT.toString())
            CapabilityLine("System download service", "Supported")
            CapabilityLine("Notifications", if (notificationGranted) "Granted / not required" else "Permission required")
            CapabilityLine("Root binary indicator", if (rootBinary) "Detected · grant not verified" else "Not detected")
            Text("Root is not required. A binary indicator does not prove root access.", color = Color(0xFF9AAAC4), fontSize = 10.sp)
        }
    }

    @Composable
    private fun CapabilityLine(label: String, value: String) {
        Row(Modifier.fillMaxWidth().padding(vertical = 5.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(label, color = Color(0xFF91A2BC), fontSize = 11.sp)
            Text(value, color = Color(0xFFC8D8F2), fontSize = 11.sp)
        }
    }

    private fun queryDownloads(): List<TransferRow> {
        val cursor = manager.query(DownloadManager.Query())
        val result = mutableListOf<TransferRow>()
        cursor.use {
            val idCol = it.getColumnIndex(DownloadManager.COLUMN_ID)
            val titleCol = it.getColumnIndex(DownloadManager.COLUMN_TITLE)
            val statusCol = it.getColumnIndex(DownloadManager.COLUMN_STATUS)
            val downloadedCol = it.getColumnIndex(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR)
            val totalCol = it.getColumnIndex(DownloadManager.COLUMN_TOTAL_SIZE_BYTES)
            val reasonCol = it.getColumnIndex(DownloadManager.COLUMN_REASON)
            val uriCol = it.getColumnIndex(DownloadManager.COLUMN_URI)
            while (it.moveToNext()) {
                val status = when (it.getInt(statusCol)) {
                    DownloadManager.STATUS_PENDING -> "Queued"
                    DownloadManager.STATUS_RUNNING -> "Downloading"
                    DownloadManager.STATUS_PAUSED -> "Paused by system"
                    DownloadManager.STATUS_SUCCESSFUL -> "Completed"
                    DownloadManager.STATUS_FAILED -> "Failed"
                    else -> "Unknown"
                }
                val reason = if (status == "Failed" || status.startsWith("Paused")) it.getInt(reasonCol).takeIf { v -> v != 0 }?.toString() else null
                result += TransferRow(it.getLong(idCol), it.getString(titleCol) ?: "Download", status,
                    it.getLong(downloadedCol), it.getLong(totalCol), reason, it.getString(uriCol) ?: "")
            }
        }
        return result
    }

    private fun formatBytes(bytes: Long): String {
        if (bytes < 1024) return "$bytes B"
        val kb = bytes / 1024.0
        if (kb < 1024) return String.format(Locale.US, "%.1f KB", kb)
        val mb = kb / 1024.0
        if (mb < 1024) return String.format(Locale.US, "%.1f MB", mb)
        return String.format(Locale.US, "%.2f GB", mb / 1024.0)
    }
}
