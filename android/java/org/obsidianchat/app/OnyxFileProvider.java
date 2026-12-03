package org.obsidianchat.app;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;

public final class OnyxFileProvider extends ContentProvider {
    private static final String AUTHORITY = "org.obsidianchat.app.fileprovider";

    public static String getUpdatesDir(Context ctx) {
        if (ctx == null) {
            return "";
        }
        File dir = new File(ctx.getCacheDir(), "updates");
        if (!dir.exists()) {
            dir.mkdirs();
        }
        return dir.getAbsolutePath();
    }

    public static boolean installApk(Context ctx, String apkPath) {
        if (ctx == null || apkPath == null || apkPath.isEmpty()) {
            return false;
        }
        try {
            File file = new File(apkPath).getCanonicalFile();
            File updatesDir = new File(ctx.getCacheDir(), "updates").getCanonicalFile();
            String prefix = updatesDir.getPath() + File.separator;
            if (!file.getPath().startsWith(prefix) || !file.isFile()) {
                return false;
            }
            Uri contentUri = Uri.parse("content://" + AUTHORITY + "/" + Uri.encode(file.getName()));
            Intent intent = new Intent(Intent.ACTION_VIEW);
            intent.setDataAndType(contentUri, "application/vnd.android.package-archive");
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_GRANT_READ_URI_PERMISSION);
            ctx.startActivity(intent);
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        Context ctx = getContext();
        if (ctx == null || uri == null) {
            throw new FileNotFoundException("Missing context or URI");
        }
        String name = uri.getLastPathSegment();
        if (name == null || name.isEmpty()) {
            throw new FileNotFoundException("Missing file name");
        }
        try {
            File updatesDir = new File(ctx.getCacheDir(), "updates").getCanonicalFile();
            File target = new File(updatesDir, name).getCanonicalFile();
            if (!target.getPath().startsWith(updatesDir.getPath() + File.separator) || !target.isFile()) {
                throw new FileNotFoundException("Invalid update file");
            }
            return ParcelFileDescriptor.open(target, ParcelFileDescriptor.MODE_READ_ONLY);
        } catch (IOException e) {
            throw new FileNotFoundException(e.getMessage());
        }
    }

    @Override
    public String getType(Uri uri) {
        if (uri != null && uri.toString().toLowerCase().endsWith(".apk")) {
            return "application/vnd.android.package-archive";
        }
        return "application/octet-stream";
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] selectionArgs, String sortOrder) {
        return null;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        return 0;
    }
}
