package com.ldjx.accountmanager

import android.Manifest
import android.content.ContentValues
import android.content.Context
import android.content.pm.PackageManager
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import java.io.OutputStream

class AccountDownloadFileProvider : FileProvider()

internal object AndroidDownloads {
    data class Saved(
        val filename: String,
        val mimeType: String,
        val openUri: Uri?,
        val publicDownloads: Boolean,
        val directory: File? = null,
    )

    fun save(context: Context, filename: String, mimeType: String, writer: (OutputStream) -> Unit): Saved {
        require(filename.isNotBlank() && filename != "." && filename != ".." &&
            filename.none { it == '/' || it == '\\' || it.isISOControl() }) {
            AccountSessionLanguage.text("无效的文件名", "Invalid filename")
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val resolver = context.contentResolver
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, filename)
                put(MediaStore.Downloads.MIME_TYPE, mimeType)
                put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            val collection = MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
            val uri = resolver.insert(collection, values)
                ?: error(AccountSessionLanguage.text("无法创建下载文件", "Unable to create download file"))
            try {
                resolver.openOutputStream(uri, "w")?.use(writer)
                    ?: error(AccountSessionLanguage.text("无法写入下载文件", "Unable to write download file"))
                val published = resolver.update(uri, ContentValues().apply {
                    put(MediaStore.Downloads.IS_PENDING, 0)
                }, null, null)
                check(published > 0) {
                    AccountSessionLanguage.text("无法发布下载文件", "Unable to publish download file")
                }
                val actualName = runCatching {
                    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                        if (cursor.moveToFirst()) cursor.getString(0) else null
                    }
                }.getOrNull()?.takeIf { it.isNotBlank() } ?: filename
                return Saved(actualName, mimeType, uri, publicDownloads = true)
            } catch (error: Throwable) {
                runCatching { resolver.delete(uri, null, null) }
                throw error
            }
        }

        val publicDownloads = ContextCompat.checkSelfPermission(context, Manifest.permission.WRITE_EXTERNAL_STORAGE) ==
            PackageManager.PERMISSION_GRANTED && Environment.getExternalStorageState() == Environment.MEDIA_MOUNTED
        val directory = if (publicDownloads) {
            Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        } else {
            context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: File(context.filesDir, "Download")
        }
        check(directory.isDirectory || directory.mkdirs() || directory.isDirectory) {
            AccountSessionLanguage.text("无法创建下载目录", "Unable to create download folder")
        }
        val dot = filename.lastIndexOf('.')
        val stem = if (dot > 0) filename.substring(0, dot) else filename
        val suffix = if (dot > 0) filename.substring(dot) else ""
        var counter = 0
        var file: File
        do {
            file = File(directory, if (counter == 0) filename else "$stem ($counter)$suffix")
            counter += 1
        } while (!file.createNewFile())
        try {
            file.outputStream().use(writer)
        } catch (error: Throwable) {
            file.delete()
            throw error
        }
        if (publicDownloads) {
            MediaScannerConnection.scanFile(context, arrayOf(file.absolutePath), arrayOf(mimeType), null)
        }
        val uri = runCatching {
            FileProvider.getUriForFile(context, "${context.packageName}.downloadprovider", file)
        }.getOrNull()
        return Saved(file.name, mimeType, uri, publicDownloads, directory)
    }
}
