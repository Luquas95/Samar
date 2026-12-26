package io.github.luquas95.samar;

import android.Manifest;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.provider.Settings;
import android.util.Log;
import android.view.KeyEvent;
import android.widget.Toast;
import androidx.core.view.WindowCompat;
import com.google.androidgamesdk.GameActivity;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Aktivita Samaru: GameActivity (ADR 0042) s několika úpravami.
 *
 * <p>Okno končí u systémových lišt. Okno GameActivity se jinak kreslí i pod stavový řádek
 * a navigační lištu a povrch zabírá celou obrazovku. S {@code setDecorFitsSystemWindows(true)} je
 * povrch jen ve volné ploše a díky {@code adjustResize} se zmenší i nad softwarovou klávesnicí.
 *
 * <p>Navigační klávesy (šipky, Home, End, Page Up/Down) jdou rovnou do aplikace. GameTextInput by
 * jimi posouval kurzor jen ve svém bufferu a kurzor v editoru by stál.
 *
 * <p>Úložiště: {@link #storageRoot} vrátí kořen sdíleného úložiště, složky a soubory pak aplikace
 * prochází sama. Jádro pracuje s cestami, proto vault ve sdílené složce potřebuje přístup ke všem
 * souborům (stejně jako aplikace v Kotlinu).
 *
 * <p>Slovníky kontroly pravopisu z assets se zkopírují do úložiště aplikace, kde je čte Rust.
 */
public class SamarActivity extends GameActivity {
    private static final int REQUEST_LEGACY_STORAGE = 4103;

    private static volatile SamarActivity instance;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        // Před super.onCreate: ta už spouští nativní vlákno, které slovníky čte.
        copyDictionaries();
        super.onCreate(savedInstanceState);
        WindowCompat.setDecorFitsSystemWindows(getWindow(), true);
        instance = this;
    }

    @Override
    protected void onDestroy() {
        if (instance == this) {
            instance = null;
        }
        super.onDestroy();
    }

    /**
     * Vrátí kořen sdíleného úložiště. Bez přístupu k němu o přístup požádá a vrátí prázdný text.
     * Volá nativní kód mimo hlavní vlákno.
     */
    public static String storageRoot() {
        final SamarActivity activity = instance;
        if (activity == null) {
            return "";
        }
        if (activity.hasStorageAccess()) {
            return Environment.getExternalStorageDirectory().getAbsolutePath();
        }
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    activity.requestStorageAccess();
                } catch (RuntimeException e) {
                    activity.say("Nastavení přístupu k souborům se nepodařilo otevřít.");
                }
            }
        });
        return "";
    }

    private boolean hasStorageAccess() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            return Environment.isExternalStorageManager();
        }
        return checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE)
                == PackageManager.PERMISSION_GRANTED;
    }

    private void requestStorageAccess() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            say("Povol Samaru přístup ke všem souborům a pak volbu zopakuj.");
            Uri self = Uri.parse("package:" + getPackageName());
            try {
                startActivity(new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, self));
            } catch (RuntimeException e) {
                startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
            }
        } else {
            say("Povol Samaru přístup k úložišti a pak volbu zopakuj.");
            requestPermissions(
                    new String[] {
                        Manifest.permission.READ_EXTERNAL_STORAGE,
                        Manifest.permission.WRITE_EXTERNAL_STORAGE
                    },
                    REQUEST_LEGACY_STORAGE);
        }
    }

    private void say(String message) {
        Toast.makeText(this, message, Toast.LENGTH_LONG).show();
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (isNavigationKey(event.getKeyCode())) {
            switch (event.getAction()) {
                case KeyEvent.ACTION_DOWN:
                    return onKeyDown(event.getKeyCode(), event);
                case KeyEvent.ACTION_UP:
                    return onKeyUp(event.getKeyCode(), event);
                default:
                    break;
            }
        }
        return super.dispatchKeyEvent(event);
    }

    /** Zkopíruje slovníky z assets do {@code getFilesDir()/dictionaries}, chybí-li nebo se liší velikost. */
    private void copyDictionaries() {
        File folder = new File(getFilesDir(), "dictionaries");
        try {
            String[] names = getAssets().list("dictionaries");
            if (names == null || (!folder.isDirectory() && !folder.mkdirs())) {
                return;
            }
            for (String name : names) {
                File target = new File(folder, name);
                try (InputStream in = getAssets().open("dictionaries/" + name)) {
                    // U assetu vrací available() celou zbývající (rozbalenou) délku.
                    if (target.isFile() && target.length() == in.available()) {
                        continue;
                    }
                    // Přerušené kopírování nesmí nechat neúplný slovník pod správným jménem.
                    File part = new File(folder, name + ".part");
                    try (OutputStream out = new FileOutputStream(part)) {
                        byte[] buffer = new byte[64 * 1024];
                        for (int read = in.read(buffer); read > 0; read = in.read(buffer)) {
                            out.write(buffer, 0, read);
                        }
                    }
                    if (!part.renameTo(target)) {
                        throw new IOException("přejmenování " + name);
                    }
                }
            }
        } catch (IOException error) {
            Log.w("samar", "Slovníky pravopisu se nepodařilo zkopírovat", error);
        }
    }

    private static boolean isNavigationKey(int keyCode) {
        switch (keyCode) {
            case KeyEvent.KEYCODE_DPAD_UP:
            case KeyEvent.KEYCODE_DPAD_DOWN:
            case KeyEvent.KEYCODE_DPAD_LEFT:
            case KeyEvent.KEYCODE_DPAD_RIGHT:
            case KeyEvent.KEYCODE_MOVE_HOME:
            case KeyEvent.KEYCODE_MOVE_END:
            case KeyEvent.KEYCODE_PAGE_UP:
            case KeyEvent.KEYCODE_PAGE_DOWN:
                return true;
            default:
                return false;
        }
    }
}
