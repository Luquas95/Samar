package io.github.luquas95.samar;

import android.os.Bundle;
import android.view.KeyEvent;
import androidx.core.view.WindowCompat;
import com.google.androidgamesdk.GameActivity;

/**
 * Aktivita Samaru: GameActivity (ADR 0042) s dvěma úpravami.
 *
 * <p>Okno končí u systémových lišt. Okno GameActivity se jinak kreslí i pod stavový řádek
 * a navigační lištu a povrch zabírá celou obrazovku. S {@code setDecorFitsSystemWindows(true)} je
 * povrch jen ve volné ploše a díky {@code adjustResize} se zmenší i nad softwarovou klávesnicí.
 *
 * <p>Navigační klávesy (šipky, Home, End, Page Up/Down) jdou rovnou do aplikace. GameTextInput by
 * jimi posouval kurzor jen ve svém bufferu a kurzor v editoru by stál.
 */
public class SamarActivity extends GameActivity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        WindowCompat.setDecorFitsSystemWindows(getWindow(), true);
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
