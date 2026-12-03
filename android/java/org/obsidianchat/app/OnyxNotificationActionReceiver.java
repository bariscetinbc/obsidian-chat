package org.obsidianchat.app;

import android.app.NotificationManager;
import android.app.RemoteInput;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;

public final class OnyxNotificationActionReceiver extends BroadcastReceiver {
    public static final String ACTION_REPLY = "org.obsidianchat.app.ACTION_REPLY";
    public static final String ACTION_MARK_READ = "org.obsidianchat.app.ACTION_MARK_READ";
    public static final String KEY_QUICK_REPLY = "key_quick_reply";
    public static final String EXTRA_ACCOUNT_ID = "account_id";
    public static final String EXTRA_CHAT_ID = "chat_id";
    public static final String EXTRA_CHAT_JID = "chat_jid";
    public static final String EXTRA_NOTIF_ID = "notif_id";

    public static final int KIND_REPLY = 1;
    public static final int KIND_MARK_READ = 2;

    private static native void nativeOnNotificationAction(
        Context appContext,
        String dataDir,
        long accountId,
        long chatId,
        String chatJid,
        int kind,
        String replyText
    );

    @Override
    public void onReceive(Context context, Intent intent) {
        if (context == null || intent == null) {
            return;
        }
        String action = intent.getAction();
        final long accountId = intent.getLongExtra(EXTRA_ACCOUNT_ID, 0L);
        final long chatId = intent.getLongExtra(EXTRA_CHAT_ID, 0L);
        String rawJid = intent.getStringExtra(EXTRA_CHAT_JID);
        final String chatJid = rawJid != null ? rawJid : "";
        final int notifId = intent.getIntExtra(EXTRA_NOTIF_ID, -1);

        if (notifId >= 0) {
            NotificationManager nm = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
            if (nm != null) {
                nm.cancel(notifId);
            }
        }
        if (accountId <= 0 || (chatId <= 0 && chatJid.isEmpty())) {
            return;
        }

        final int kind;
        final String replyText;
        if (ACTION_REPLY.equals(action)) {
            kind = KIND_REPLY;
            Bundle results = RemoteInput.getResultsFromIntent(intent);
            CharSequence seq = results != null ? results.getCharSequence(KEY_QUICK_REPLY) : null;
            replyText = seq != null ? seq.toString().trim() : "";
            if (replyText.isEmpty()) {
                return;
            }
        } else if (ACTION_MARK_READ.equals(action)) {
            kind = KIND_MARK_READ;
            replyText = "";
        } else {
            return;
        }

        final PendingResult pending = goAsync();
        final Context appCtx = context.getApplicationContext();
        final String dataDir = appCtx.getFilesDir().getAbsolutePath();
        Thread worker = new Thread(new Runnable() {
            @Override
            public void run() {
                try {
                    System.loadLibrary("obsidian_chat");
                    nativeOnNotificationAction(appCtx, dataDir, accountId, chatId, chatJid, kind, replyText);
                } catch (Throwable ignored) {
                } finally {
                    pending.finish();
                }
            }
        }, "onyxhub-notif-action");
        worker.start();
    }
}
