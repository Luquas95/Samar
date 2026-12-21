package io.github.luquas95.samar.ui.reading

import android.annotation.SuppressLint
import android.content.Context
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.viewinterop.AndroidView
import io.github.luquas95.samar.R
import io.github.luquas95.samar.ui.theme.LocalSamarPalette
import io.github.luquas95.samar.ui.theme.LocalThemePalette
import io.github.luquas95.samar.ui.theme.diagramTheme

/**
 * Režim čtení: vykreslená poznámka ve WebView. [html] = fragment z jádra (`readingHtml`),
 * stránku kolem něj ([readingDocument]) a barvy z tématu doplní komponenta sama. Při změně
 * [html] (např. po přepnutí úkolu) zůstane posun stránky, stejně jako po otočení obrazovky.
 *
 * [scrollToLine] = řádek zdroje, na jehož blok (nadpis s `data-line`) skočit; po skoku se
 * zavolá [onScrollConsumed]. Klepnutí na odkaz, tag nebo úkol přijde jako [ReadingAction];
 * stránka sama nikam nenaviguje. [baseUrl] = základ relativních obrázků (`file://` kořene
 * vaultu); jen s ním smí WebView číst soubory, jinak nic mimo stránku.
 */
@Composable
fun ReadingView(
    html: String,
    scrollToLine: Int?,
    onScrollConsumed: () -> Unit,
    onAction: (ReadingAction) -> Unit,
    modifier: Modifier = Modifier,
    baseUrl: String? = null,
) {
    val palette = LocalThemePalette.current
    val colors = remember(palette) { ReadingColors.from(palette) }
    val background = palette.bg.toArgb()
    val description = stringResource(R.string.reading_description)
    val currentAction by rememberUpdatedState(onAction)
    val currentConsumed by rememberUpdatedState(onScrollConsumed)
    // Posun přežije otočení i znovuvytvoření WebView (pád vykreslovacího procesu). Pole, ne stav
    // Compose: zápis při posouvání nemá spouštět novou kompozici.
    val savedScroll = rememberSaveable { intArrayOf(0) }
    // Callouty přepnuté klepnutím (klíč → sbalený): po novém HTML (úprava, přepnutí úkolu)
    // i po otočení zůstanou, jak je uživatel nechal. Mapa, ne stav Compose (jako posun).
    val savedCallouts = rememberSaveable { HashMap<String, Boolean>() }
    var generation by remember { mutableIntStateOf(0) }
    // Posun čte `update` z [ReadingHolder] (ne ze stavu Compose), aby se při posouvání znovu nespouštěl.
    val holder = remember { ReadingHolder(savedCallouts).also { it.scroll = savedScroll[0] } }

    key(generation) {
        AndroidView(
            modifier = modifier,
            factory = { context ->
                createWebView(
                    context = context,
                    allowFiles = baseUrl?.startsWith("file:") == true,
                    holder = holder,
                    onAction = { currentAction(it) },
                    onScroll = { y ->
                        holder.scroll = y
                        savedScroll[0] = y
                    },
                    onConsumed = { currentConsumed() },
                    onGone = {
                        holder.reset()
                        generation++
                    },
                )
            },
            update = { view ->
                view.setBackgroundColor(background)
                view.contentDescription = description
                val content = ReadingContent(html, colors, baseUrl)
                if (holder.content != content) {
                    // Před novým načtením si zapamatuj posun (stránka se načte od začátku).
                    if (holder.ready) {
                        holder.scroll = view.scrollY
                        savedScroll[0] = view.scrollY
                    }
                    holder.content = content
                    holder.ready = false
                    val page = readingDocument(html, colors, holder.scroll, callouts = holder.callouts)
                    view.loadDataWithBaseURL(baseUrl, page, "text/html", "utf-8", null)
                }
                if (scrollToLine != null) {
                    holder.pendingLine = scrollToLine
                    if (holder.ready) holder.applyPending(view) { currentConsumed() }
                }
            },
            onRelease = { view ->
                holder.reset()
                view.stopLoading()
                view.webViewClient = WebViewClient()
                view.setOnScrollChangeListener(null)
                view.destroy()
            },
        )
    }
}

/** Co je ve WebView načtené; jiný obsah = nové načtení. */
private data class ReadingContent(val html: String, val colors: ReadingColors, val baseUrl: String?)

/** Stav WebView mezi `update` a `WebViewClient` (jen hlavní vlákno). */
private class ReadingHolder(val callouts: MutableMap<String, Boolean>) {
    var content: ReadingContent? = null
    var ready: Boolean = false
    var pendingLine: Int? = null
    var scroll: Int = 0

    fun reset() {
        content = null
        ready = false
        pendingLine = null
    }

    /** Zapamatuje stav calloutu (nejvýš [MAX_CALLOUT_STATES]; při plné mapě se jeden zapomene). */
    fun rememberCallout(key: String, collapsed: Boolean) {
        callouts.remove(key)
        if (callouts.size >= MAX_CALLOUT_STATES) callouts.keys.firstOrNull()?.let { callouts.remove(it) }
        callouts[key] = collapsed
    }

    /** Skočí na čekající řádek; [onConsumed] až mimo fázi kompozice. */
    fun applyPending(view: WebView, onConsumed: () -> Unit) {
        val line = pendingLine ?: return
        pendingLine = null
        view.evaluateJavascript("window.samarScrollToLine&&window.samarScrollToLine($line)", null)
        view.post(onConsumed)
    }
}

@SuppressLint("SetJavaScriptEnabled")
private fun createWebView(
    context: Context,
    allowFiles: Boolean,
    holder: ReadingHolder,
    onAction: (ReadingAction) -> Unit,
    onScroll: (Int) -> Unit,
    onConsumed: () -> Unit,
    onGone: () -> Unit,
): WebView =
    WebView(context).apply {
        settings.apply {
            // Skript je jen náš (CSP s nonce): klepnutí na úkol a skok na nadpis.
            javaScriptEnabled = true
            domStorageEnabled = false
            allowFileAccess = allowFiles
            allowContentAccess = false
            blockNetworkLoads = true
            cacheMode = WebSettings.LOAD_NO_CACHE
            mediaPlaybackRequiresUserGesture = true
            setGeolocationEnabled(false)
            javaScriptCanOpenWindowsAutomatically = false
            setSupportMultipleWindows(false)
            builtInZoomControls = true
            displayZoomControls = false
            loadWithOverviewMode = false
            useWideViewPort = false
        }
        isVerticalScrollBarEnabled = true
        setOnScrollChangeListener { _, _, y, _, _ -> if (holder.ready) onScroll(y) }
        webViewClient =
            object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                    // Stránka nikam nenaviguje; známé odkazy převezme aplikace.
                    val url = request.url.toString()
                    val callout = parseCalloutUrl(url)
                    if (callout != null) {
                        holder.rememberCallout(callout.first, callout.second)
                    } else {
                        parseReadingUrl(url)?.let(onAction)
                    }
                    return true
                }

                override fun onPageFinished(view: WebView, url: String?) {
                    holder.ready = true
                    holder.applyPending(view, onConsumed)
                }

                override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                    // Pád vykreslovacího procesu nesmí shodit aplikaci: WebView se vytvoří znovu.
                    onGone()
                    return true
                }
            }
    }
