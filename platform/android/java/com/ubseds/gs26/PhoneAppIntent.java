package com.ubseds.gs26;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;

/** Internal app links must survive a launcher alias being disabled. */
public final class PhoneAppIntent {
    private PhoneAppIntent() {}

    public static Intent open(Context context) {
        return Intent.makeMainActivity(new ComponentName(context, "dev.dioxus.main.MainActivity"))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
    }
}
