package io.github.luquas95.samar.ui.reading

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import io.github.luquas95.samar.ui.theme.SamarPalette
import java.io.ByteArrayOutputStream
import java.security.SecureRandom
import java.util.Base64

/** Barvy stránky režimu čtení jako CSS (`#rrggbb` nebo `rgba(…)`). */
data class ReadingColors(
    val bg: String,
    val fg: String,
    val heading: String,
    val accent: String,
    val muted: String,
    val border: String,
    val selection: String,
    val mark: String,
    val error: String,
    val dark: Boolean,
) {
    companion object {
        /** Barvy z tématu aplikace. */
        fun from(palette: SamarPalette): ReadingColors =
            ReadingColors(
                bg = css(palette.bg),
                fg = css(palette.fg),
                heading = css(palette.heading),
                accent = css(palette.accent),
                muted = css(palette.muted),
                border = css(palette.border),
                selection = css(palette.selection),
                mark = css(palette.highlight.yellow),
                error = css(palette.error),
                dark = palette.isDark,
            )

        /** Compose barva → CSS; plně krytá jako `#rrggbb`, jinak `rgba(r,g,b,a)`. */
        fun css(color: Color): String {
            val argb = color.toArgb()
            val a = (argb ushr 24) and 0xFF
            val r = (argb shr 16) and 0xFF
            val g = (argb shr 8) and 0xFF
            val b = argb and 0xFF
            return if (a == 0xFF) {
                "#%02x%02x%02x".format(r, g, b)
            } else {
                "rgba($r,$g,$b,${"%.3f".format(java.util.Locale.ROOT, a / 255.0)})"
            }
        }
    }
}

/** Co uživatel v režimu čtení udělal (klepnutí na odkaz, tag, úkol). */
sealed interface ReadingAction {
    /** Wikilink `[[cíl]]` (cíl bez úprav, jak je v textu, i s `#nadpis` / `|alias`). */
    data class WikiLink(val target: String) : ReadingAction

    /** Markdown odkaz na soubor ve vaultu (relativní cesta, může mít `#kotvu`). */
    data class MarkdownLink(val target: String) : ReadingAction

    /** Tag bez `#`. */
    data class Tag(val tag: String) : ReadingAction

    /** Vnější odkaz (`http(s):`, `mailto:`), otevře ho systém. */
    data class External(val url: String) : ReadingAction

    /** Přepnout úkol na řádku [line] (0 = první řádek souboru, jako `data-line`). */
    data class ToggleTask(val line: Int) : ReadingAction
}

/** Schémata odkazů, která posílá jádro (`readingHtml`) a skript stránky. */
internal object ReadingSchemes {
    const val WIKI = "samar-wiki:"
    const val MARKDOWN = "samar-md:"
    const val TAG = "samar-tag:"
    const val TASK = "samar-task:"

    /** Skript stránky: callout sbalen (`1`) / rozbalen (`0`) a jeho klíč, `samar-callout:1:klíč`. */
    const val CALLOUT = "samar-callout:"
}

/** Klíč calloutu ze skriptu: `encodeURIComponent` (s `'` → `%27`), tedy bez uvozovek a `<`. */
private val CALLOUT_KEY = Regex("^[A-Za-z0-9%._~!*()-]{1,400}$")

/** Nejvýš tolik zapamatovaných stavů calloutů (víc jich poznámka rozumně nemá). */
internal const val MAX_CALLOUT_STATES = 200

/**
 * Stav calloutu z adresy `samar-callout:1:klíč` (klepnutí na titulek): klíč a `true` = sbalený.
 * `null` = jiná nebo neplatná adresa.
 */
fun parseCalloutUrl(url: String): Pair<String, Boolean>? {
    if (!url.startsWith(ReadingSchemes.CALLOUT)) return null
    val rest = url.removePrefix(ReadingSchemes.CALLOUT)
    val collapsed =
        when (rest.substringBefore(':', missingDelimiterValue = "")) {
            "1" -> true
            "0" -> false
            else -> return null
        }
    val key = rest.substringAfter(':')
    return if (CALLOUT_KEY.matches(key)) key to collapsed else null
}

/** Stavy calloutů jako objekt JS (`{'klíč':1}`); neplatné klíče se vynechají. */
internal fun calloutStatesScript(states: Map<String, Boolean>): String =
    states.entries
        .filter { CALLOUT_KEY.matches(it.key) }
        .joinToString(",", prefix = "{", postfix = "}") { (key, collapsed) -> "'$key':${if (collapsed) 1 else 0}" }

/**
 * Akce podle adresy, na kterou stránka chce přejít; `null` = adresa se ignoruje (stránka nikam
 * jinam nenaviguje). Vnější jsou jen `http`, `https` a `mailto`.
 */
fun parseReadingUrl(url: String): ReadingAction? {
    val value = url.trim()
    return when {
        value.startsWith(ReadingSchemes.WIKI) -> nonEmpty(value, ReadingSchemes.WIKI)?.let(ReadingAction::WikiLink)
        value.startsWith(ReadingSchemes.MARKDOWN) -> nonEmpty(value, ReadingSchemes.MARKDOWN)?.let(ReadingAction::MarkdownLink)
        value.startsWith(ReadingSchemes.TAG) ->
            nonEmpty(value, ReadingSchemes.TAG)?.removePrefix("#")?.takeIf { it.isNotEmpty() }?.let(ReadingAction::Tag)
        value.startsWith(ReadingSchemes.TASK) ->
            value.removePrefix(ReadingSchemes.TASK).toIntOrNull()?.takeIf { it >= 0 }?.let(ReadingAction::ToggleTask)
        EXTERNAL.any { value.startsWith(it, ignoreCase = true) } -> ReadingAction.External(value)
        else -> null
    }
}

private val EXTERNAL = listOf("http://", "https://", "mailto:")

private fun nonEmpty(value: String, scheme: String): String? = percentDecode(value.removePrefix(scheme)).takeIf { it.isNotEmpty() }

/**
 * Dekóduje `%XX` (UTF-8). Na rozdíl od `URLDecoder` nechá `+` být a neplatnou sekvenci
 * (`%`, `%G1`) ponechá tak, jak je, místo výjimky.
 */
fun percentDecode(value: String): String {
    if ('%' !in value) return value
    val out = ByteArrayOutputStream(value.length)
    var i = 0
    while (i < value.length) {
        val c = value[i]
        if (c == '%' && i + 2 < value.length) {
            val hi = Character.digit(value[i + 1], 16)
            val lo = Character.digit(value[i + 2], 16)
            if (hi >= 0 && lo >= 0) {
                out.write(hi * 16 + lo)
                i += 3
                continue
            }
        }
        // Náhradní páry (emoji) zakóduj jako celek.
        val width = if (c.isHighSurrogate() && i + 1 < value.length) 2 else 1
        val bytes = value.substring(i, i + width).toByteArray(Charsets.UTF_8)
        out.write(bytes, 0, bytes.size)
        i += width
    }
    return out.toString(Charsets.UTF_8.name())
}

private val random = SecureRandom()

/** Náhodná hodnota pro `nonce` skriptu (jen náš skript smí běžet, ne skript z poznámky). */
internal fun newNonce(): String {
    val bytes = ByteArray(16)
    random.nextBytes(bytes)
    return Base64.getEncoder().withoutPadding().encodeToString(bytes).replace('+', '-').replace('/', '_')
}

/**
 * Celá stránka režimu čtení kolem [fragment] (HTML z jádra, `readingHtml`): styl podle [colors],
 * CSP (žádné vzdálené zdroje ani cizí skripty), skript pro klepnutí na úkol a obnovu posunu
 * na [restoreScrollY] px. [callouts] = stavy sbalitelných calloutů, které uživatel přepnul
 * (klíč z [parseCalloutUrl] → sbalený); po překreslení zůstanou. [nonce] jen kvůli testům.
 */
fun readingDocument(
    fragment: String,
    colors: ReadingColors,
    restoreScrollY: Int,
    nonce: String = newNonce(),
    callouts: Map<String, Boolean> = emptyMap(),
): String {
    val scroll = restoreScrollY.coerceAtLeast(0)
    return buildString {
        append("<!DOCTYPE html><html><head><meta charset=\"utf-8\">")
        append("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">")
        append("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; ")
        append("img-src data: file: content:; style-src 'unsafe-inline'; font-src data: file:; ")
        append("script-src 'nonce-").append(nonce).append("'\">")
        append("<meta name=\"color-scheme\" content=\"").append(if (colors.dark) "dark" else "light").append("\">")
        append("<style>").append(css(colors)).append("</style></head><body><main id=\"samar\">")
        append(fragment)
        append("</main><script nonce=\"").append(nonce).append("\">")
        append(script(scroll, calloutStatesScript(callouts)))
        append("</script></body></html>")
    }
}

private fun css(c: ReadingColors): String =
    """
    :root{--bg:${c.bg};--fg:${c.fg};--heading:${c.heading};--accent:${c.accent};--muted:${c.muted};--border:${c.border};--sel:${c.selection};--mark:${c.mark};--error:${c.error}}
    ${fontFaces()}
    html,body{margin:0;padding:0;background:var(--bg);color:var(--fg)}
    body{font:16px/1.6 'Figtree',sans-serif;-webkit-text-size-adjust:100%;overflow-wrap:anywhere}
    main{padding:12px 16px 48px;max-width:960px;margin:0 auto}
    ::selection{background:var(--sel)}
    h1,h2,h3,h4,h5,h6{color:var(--heading);font-weight:700;line-height:1.3;margin:1.2em 0 .5em}
    h1{font-size:1.7em}h2{font-size:1.45em}h3{font-size:1.25em}h4{font-size:1.1em}h5,h6{font-size:1em}
    a{color:var(--accent);text-decoration:underline}
    a.internal-link{text-decoration:none;border-bottom:1px solid var(--accent)}
    a.internal-link.missing,a.internal-link.is-unresolved{opacity:.65;border-bottom-style:dashed}
    a.tag{text-decoration:none;border:1px solid var(--border);border-radius:1em;padding:0 .5em;white-space:nowrap}
    hr{border:0;border-top:1px solid var(--border);margin:1.5em 0}
    blockquote{margin:1em 0;padding:0 0 0 12px;border-left:3px solid var(--muted);color:var(--fg)}
    code{font-family:monospace;font-size:.92em;border:1px solid var(--muted);border-radius:6px;padding:0 .25em}
    pre{border:1px solid var(--muted);border-radius:8px;padding:10px 12px;overflow-x:auto;line-height:1.45}
    pre code{border:0;padding:0;font-size:.88em}
    table{border-collapse:collapse;display:block;overflow-x:auto;max-width:100%;margin:1em 0}
    th,td{border:1px solid var(--muted);padding:6px 10px;vertical-align:top}
    th{color:var(--accent);text-align:left}
    img{max-width:100%;height:auto}
    img.math{max-width:none;vertical-align:middle}
    span.math-display{display:block;overflow-x:auto;text-align:center;margin:1em 0}
    figure{margin:1em 0}
    figure.mermaid{overflow-x:auto;text-align:center}
    figure.mermaid svg{max-width:100%;height:auto}
    mark,mark.samar-mark{background:var(--mark);color:#000;border-radius:2px;padding:0 .1em}
    kbd{font-family:monospace;font-size:.88em;border:1px solid var(--border);border-bottom-width:2px;border-radius:4px;padding:0 .35em;white-space:nowrap}
    details{border:1px solid var(--border);border-radius:6px;padding:6px 12px;margin:1em 0}
    summary{color:var(--accent);font-weight:600;cursor:pointer}
    details[open]>summary{margin-bottom:.4em}
    ul,ol{padding-left:1.6em}
    li.task-list-item,li:has(>input.task){list-style:none}
    li:has(>input.task){margin-left:-1.4em}
    input.task{-webkit-appearance:none;appearance:none;box-sizing:border-box;position:relative;display:inline-block;width:20px;height:20px;margin:0 .5em 0 0;vertical-align:-4px;border:2px solid var(--muted);border-radius:4px;background:transparent;cursor:pointer}
    input.task:checked{border-color:var(--accent)}
    input.task:checked::after{content:'';position:absolute;left:5px;top:1px;width:5px;height:10px;border:solid var(--accent);border-width:0 2px 2px 0;transform:rotate(45deg)}
    input.task[data-task]{border-color:var(--accent)}
    input.task[data-task]::after{content:attr(data-task);position:absolute;left:0;top:0;width:100%;height:100%;border:0;transform:none;font:bold 13px/16px monospace;text-align:center;color:var(--accent)}
    input.task.task-in-progress{background:linear-gradient(to right,transparent 50%,var(--sel) 50%)}
    input.task.task-cancelled,input.task.task-quote{border-color:var(--muted)}
    input.task.task-cancelled::after,input.task.task-quote::after{color:var(--muted)}
    input.task.task-forwarded,input.task.task-scheduled{border-style:dashed}
    input.task.task-question{border-color:#e5c07b}
    input.task.task-question::after{color:#e5c07b}
    input.task.task-important{border-color:var(--error)}
    input.task.task-important::after{color:var(--error)}
    input.task.task-custom{border-style:dotted}
    input.task:disabled{opacity:.6;cursor:default}
    li:has(>input.task:checked){color:var(--muted)}
    li:has(>input.task:checked)>:not(ul):not(ol){text-decoration:line-through}
    .task-done{text-decoration:line-through}
    .callout{--callout-color:var(--accent);border:1px solid var(--border);border-left:4px solid var(--callout-color);border-radius:8px;padding:8px 12px;margin:1em 0}
    .callout-title{color:var(--callout-color);font-weight:600;display:flex;gap:.4em;align-items:center}
    .callout-title svg,.callout-icon svg{width:1.1em;height:1.1em;flex:none}
    .callout-content>:first-child{margin-top:.4em}.callout-content>:last-child{margin-bottom:0}
    .callout.is-collapsible>.callout-title{cursor:pointer}
    .callout.is-collapsible>.callout-title::after{content:'▾';margin-left:auto}
    .callout.is-collapsed>.callout-title::after{content:'▸'}
    .callout.is-collapsed>:not(.callout-title){display:none}
    .footnotes{border-top:1px solid var(--border);margin-top:2em;color:var(--muted);font-size:.92em}
    .embed,.internal-embed{border-left:3px solid var(--border);padding-left:12px;margin:1em 0}
    .tok-keyword{color:var(--accent)}
    .tok-comment{color:var(--muted);font-style:italic}
    .tok-string{color:#e5c07b}
    .tok-number,.tok-constant{color:#d19a66}
    .tok-function{color:#61afef}
    .tok-type{color:#56b6c2}
    .tok-operator,.tok-punctuation{color:var(--fg)}
    """.trimIndent()

/**
 * Písmo Figtree z prostředků aplikace (`res/font`), stejné jako v editoru a na desktopu.
 * Bez něj by WebView vzal systémové `sans-serif`, které si výrobce nebo motiv telefonu mění.
 */
private fun fontFaces(): String =
    listOf(
        Triple("figtree_regular", "400", "normal"),
        Triple("figtree_italic", "400", "italic"),
        Triple("figtree_medium", "500", "normal"),
        Triple("figtree_semibold", "600", "normal"),
        Triple("figtree_bold", "700", "normal"),
        Triple("figtree_bold_italic", "700", "italic"),
    ).joinToString("") { (file, weight, style) ->
        "@font-face{font-family:'Figtree';src:url('file:///android_res/font/$file.ttf');" +
            "font-weight:$weight;font-style:$style}"
    }

/**
 * Skript stránky: klepnutí na úkol pošle `samar-task:N` (zaškrtávací pole se samo nepřepne,
 * stav určí jádro po uložení), klepnutí na titulek sbalitelného calloutu ho sbalí/rozbalí
 * a pošle `samar-callout:` se stavem (aplikace si ho pamatuje, [states] ho po překreslení
 * vrátí), obnova posunu po načtení a funkce `samarScrollToLine(n)` pro skok na nadpis / řádek.
 * Klíč calloutu = text titulku a pořadí mezi callouty se stejným titulkem.
 */
private fun script(scroll: Int, states: String): String =
    """
    (function(){
      function calloutKeys(){
        var list=document.querySelectorAll('.callout.is-collapsible'),seen={},out=[];
        for(var i=0;i<list.length;i++){
          var t=list[i].querySelector(':scope>.callout-title');
          var name=(t?t.textContent:'').trim(),n=seen[name]||0;
          seen[name]=n+1;
          out.push([list[i],encodeURIComponent(name+'\u0001'+n).replace(/'/g,'%27')]);
        }
        return out;
      }
      var states=$states,keyed=calloutKeys();
      for(var s=0;s<keyed.length;s++){
        var k=keyed[s][1];
        if(Object.prototype.hasOwnProperty.call(states,k)){keyed[s][0].classList.toggle('is-collapsed',states[k]===1);}
      }
      document.addEventListener('click',function(e){
        var t=e.target;
        if(t&&t.tagName==='INPUT'&&t.classList.contains('task')){
          e.preventDefault();
          var line=t.getAttribute('data-line');
          if(line!==null){location.href='${ReadingSchemes.TASK}'+line;}
          return;
        }
        var title=t&&t.closest?t.closest('.callout.is-collapsible>.callout-title'):null;
        if(title){
          var box=title.parentNode;
          box.classList.toggle('is-collapsed');
          var all=calloutKeys();
          for(var j=0;j<all.length;j++){
            if(all[j][0]===box){location.href='${ReadingSchemes.CALLOUT}'+(box.classList.contains('is-collapsed')?1:0)+':'+all[j][1];break;}
          }
        }
      },true);
      // Písmo zvýraznění černé nebo bílé podle kontrastu s podbarvením (jako editor a desktop).
      function rgb(v){var m=v&&v.match(/[\d.]+/g);return m&&m.length>=3?m.map(Number):null;}
      function lin(c){c=Math.round(c)/255;return c<=0.03928?c/12.92:Math.pow((c+0.055)/1.055,2.4);}
      var page=rgb(getComputedStyle(document.body).backgroundColor)||[0,0,0];
      var marks=document.querySelectorAll('mark');
      for(var q=0;q<marks.length;q++){
        var f=rgb(getComputedStyle(marks[q]).backgroundColor);
        if(!f)continue;
        var a=f.length>3?f[3]:1;
        var l=0.2126*lin(f[0]*a+page[0]*(1-a))+0.7152*lin(f[1]*a+page[1]*(1-a))+0.0722*lin(f[2]*a+page[2]*(1-a));
        marks[q].style.color=(l+0.05)/0.05>=1.05/(l+0.05)?'#000':'#fff';
      }
      // Text hotového úkolu je textový uzel: přeškrtne se v obalu (vnořené seznamy ne).
      var done=document.querySelectorAll('input.task:checked');
      for(var d=0;d<done.length;d++){
        var c=done[d],n=c.nextSibling,span=document.createElement('span');
        span.className='task-done';
        while(n&&!(n.nodeType===1&&(n.tagName==='UL'||n.tagName==='OL'))){var nx=n.nextSibling;span.appendChild(n);n=nx;}
        c.parentNode.insertBefore(span,n);
      }
      window.samarScrollToLine=function(n){
        var best=null,bestLine=-1;
        var nodes=document.querySelectorAll('[data-line]');
        for(var i=0;i<nodes.length;i++){
          var l=parseInt(nodes[i].getAttribute('data-line'),10);
          if(!isNaN(l)&&l<=n&&l>bestLine){best=nodes[i];bestLine=l;}
        }
        if(best){best.scrollIntoView({block:'start'});window.scrollBy(0,-8);}
        else{window.scrollTo(0,0);}
      };
      var y=$scroll;
      if(y>0){
        var restore=function(){window.scrollTo(0,y);};
        restore();
        window.addEventListener('load',restore);
      }
    })();
    """.trimIndent()
