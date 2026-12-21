package com.ksmxtech.sendme.sendme_android

import android.content.ContentResolver
import android.content.Context
import android.database.Cursor
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.util.Log

private const val MIME_TYPE_DIR = "vnd.android.document/directory"

/**
 * Fast ContentResolver cursor wrapper adapted from LocalSend's FastDocumentFile.
 */
class FastDocumentFile(
    private val context: Context,
    private val mime: String,
    val uri: Uri,
    val name: String,
    val size: Long,
) {
    val isDirectory: Boolean = mime == MIME_TYPE_DIR
    val isFile: Boolean = !isDirectory && mime.isNotBlank()

    fun listFiles(): List<FastDocumentFile> {
        val resolver: ContentResolver = context.contentResolver
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(
            uri,
            DocumentsContract.getDocumentId(uri)
        )
        val results = mutableListOf<FastDocumentFile>()
        var cursor: Cursor? = null
        try {
            cursor = resolver.query(
                childrenUri,
                arrayOf(
                    DocumentsContract.Document.COLUMN_MIME_TYPE,
                    DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                    DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                    DocumentsContract.Document.COLUMN_SIZE,
                ),
                null,
                null,
                null
            )
            while (cursor != null && cursor.moveToNext()) {
                val childMime = cursor.getString(0).orEmpty()
                val childId = cursor.getString(1).orEmpty()
                val childName = cursor.getString(2).orEmpty().ifBlank { "file" }
                val childSize = if (cursor.isNull(3)) 0L else cursor.getLong(3)
                results.add(
                    FastDocumentFile(
                        context = context,
                        mime = childMime,
                        uri = DocumentsContract.buildDocumentUriUsingTree(uri, childId),
                        name = childName,
                        size = childSize,
                    )
                )
            }
        } catch (e: Exception) {
            Log.w(TAG, "listFiles failed: $e")
        } finally {
            runCatching { cursor?.close() }
        }
        return results
    }

    companion object {
        private const val TAG = "FastDocumentFile"

        fun fromTreeUri(context: Context, treeUri: Uri): FastDocumentFile {
            val documentId = if (DocumentsContract.isDocumentUri(context, treeUri)) {
                DocumentsContract.getDocumentId(treeUri)
            } else {
                DocumentsContract.getTreeDocumentId(treeUri)
            }
            return FastDocumentFile(
                context = context,
                mime = MIME_TYPE_DIR,
                uri = DocumentsContract.buildDocumentUriUsingTree(treeUri, documentId),
                name = "",
                size = 0L,
            )
        }

        fun fromDocumentUri(context: Context, documentUri: Uri): FastDocumentFile? {
            var cursor: Cursor? = null
            try {
                cursor = context.contentResolver.query(
                    documentUri,
                    arrayOf(
                        OpenableColumns.DISPLAY_NAME,
                        OpenableColumns.SIZE,
                    ),
                    null,
                    null,
                    null
                )
                if (cursor != null && cursor.moveToFirst()) {
                    val nameIdx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    val sizeIdx = cursor.getColumnIndex(OpenableColumns.SIZE)
                    val name = if (nameIdx >= 0) cursor.getString(nameIdx).orEmpty() else ""
                    val size = if (sizeIdx >= 0 && !cursor.isNull(sizeIdx)) cursor.getLong(sizeIdx) else 0L
                    val mime = context.contentResolver.getType(documentUri) ?: "application/octet-stream"
                    return FastDocumentFile(
                        context = context,
                        mime = mime,
                        uri = documentUri,
                        name = name.ifBlank {
                            documentUri.lastPathSegment?.substringAfterLast('/') ?: "picked_file"
                        },
                        size = size,
                    )
                }
            } catch (e: Exception) {
                Log.w(TAG, "fromDocumentUri failed: $e")
            } finally {
                runCatching { cursor?.close() }
            }
            return null
        }
    }
}
