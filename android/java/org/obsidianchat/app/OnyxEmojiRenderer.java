package org.obsidianchat.app;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Typeface;

public final class OnyxEmojiRenderer {
    private static final Object LOCK = new Object();
    private static int sSizePx = 0;
    private static Bitmap sBitmap = null;
    private static Canvas sCanvas = null;
    private static Paint sPaint = null;
    private static int[] sArgb = null;

    private OnyxEmojiRenderer() {
    }

    public static byte[] renderEmojiRgba(String cluster, int sizePx) {
        if (cluster == null || cluster.isEmpty() || sizePx < 16 || sizePx > 256) {
            return null;
        }
        try {
            String toDraw = cluster;
            if (cluster.length() == 1) {
                char c = cluster.charAt(0);
                if (c >= 0x2000 && c <= 0x3300) {
                    toDraw = cluster + "\uFE0F";
                }
            }

            synchronized (LOCK) {
                if (sBitmap == null || sBitmap.isRecycled() || sSizePx != sizePx) {
                    if (sBitmap != null && !sBitmap.isRecycled()) {
                        sBitmap.recycle();
                    }
                    sSizePx = sizePx;
                    sBitmap = Bitmap.createBitmap(sizePx, sizePx, Bitmap.Config.ARGB_8888);
                    sCanvas = new Canvas(sBitmap);
                    sPaint = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
                    sPaint.setColor(Color.WHITE);
                    sPaint.setTextAlign(Paint.Align.CENTER);
                    sPaint.setTypeface(Typeface.DEFAULT);
                    sArgb = new int[sizePx * sizePx];
                }

                sBitmap.eraseColor(Color.TRANSPARENT);
                float textSize = sizePx * 0.78f;
                sPaint.setTextSize(textSize);
                float measuredW = sPaint.measureText(toDraw);
                if (measuredW > sizePx * 0.90f && measuredW > 0.0f) {
                    textSize = textSize * ((sizePx * 0.90f) / measuredW);
                    sPaint.setTextSize(textSize);
                }

                Paint.FontMetrics fm = sPaint.getFontMetrics();
                float baselineY = (sizePx * 0.5f) - ((fm.ascent + fm.descent) * 0.5f);
                sCanvas.drawText(toDraw, sizePx * 0.5f, baselineY, sPaint);
                sBitmap.getPixels(sArgb, 0, sizePx, 0, 0, sizePx, sizePx);

                int minX = sizePx;
                int minY = sizePx;
                int maxX = -1;
                int maxY = -1;
                for (int y = 0; y < sizePx; y++) {
                    int rowOff = y * sizePx;
                    for (int x = 0; x < sizePx; x++) {
                        int alpha = (sArgb[rowOff + x] >>> 24) & 0xFF;
                        if (alpha > 4) {
                            if (x < minX) minX = x;
                            if (x > maxX) maxX = x;
                            if (y < minY) minY = y;
                            if (y > maxY) maxY = y;
                        }
                    }
                }

                if (maxX < minX || maxY < minY) {
                    return null;
                }

                minX = Math.max(0, minX - 2);
                minY = Math.max(0, minY - 2);
                maxX = Math.min(sizePx - 1, maxX + 2);
                maxY = Math.min(sizePx - 1, maxY + 2);

                int cropW = maxX - minX + 1;
                int cropH = maxY - minY + 1;
                byte[] out = new byte[8 + cropW * cropH * 4];
                out[0] = (byte) ((cropW >>> 24) & 0xFF);
                out[1] = (byte) ((cropW >>> 16) & 0xFF);
                out[2] = (byte) ((cropW >>> 8) & 0xFF);
                out[3] = (byte) (cropW & 0xFF);
                out[4] = (byte) ((cropH >>> 24) & 0xFF);
                out[5] = (byte) ((cropH >>> 16) & 0xFF);
                out[6] = (byte) ((cropH >>> 8) & 0xFF);
                out[7] = (byte) (cropH & 0xFF);

                int dst = 8;
                for (int y = minY; y <= maxY; y++) {
                    int rowOff = y * sizePx;
                    for (int x = minX; x <= maxX; x++) {
                        int px = sArgb[rowOff + x];
                        out[dst++] = (byte) ((px >>> 16) & 0xFF);
                        out[dst++] = (byte) ((px >>> 8) & 0xFF);
                        out[dst++] = (byte) (px & 0xFF);
                        out[dst++] = (byte) ((px >>> 24) & 0xFF);
                    }
                }
                return out;
            }
        } catch (Throwable ignored) {
            return null;
        }
    }
}
