---
tags: [test/formatovani, barvy]
cssclasses: [wide]
---

# Formátování

## Zvýraznění

Běžné ==zvýraznění== v textu.

Barevné zvýraznění (formát Highlightru):
<mark style="background: #BBFABBA6;">zelená</mark>,
<mark style="background: #FFB86CA6;">oranžová</mark>,
<mark style="background: #FF5582A6;">červená</mark>,
<mark style="background: #D2B3FFA6;">fialová</mark>.

Barevný text: <span style="color: #f9e2af">žlutý</span>, <font color="#f38ba8">růžový</font>.

Zvýraznění barvou z klávesové zkratky: vyber text a stiskni Alt+Shift+1 až 4, Alt+Shift+- ho odstraní.

## Tagy

Inline tagy: #projekt, #stav/aktivni, #stav/hotovo, #vnořený/tag/hluboko, #čeština.
Nejsou tagy: #123 (jen číslice), `#v-kódu`, a URL https://example.com/#kotva.

## Poznámky pod čarou

Tvrzení s poznámkou[^1] a další[^dlouha]. Inline poznámka^[Takhle vypadá inline footnote.].

[^1]: Krátká poznámka.
[^dlouha]: Delší poznámka
    přes více řádků.

## Emoji

Piš `:smile:` nebo jen `:smi` a vyber z nabídky: 😄 👍 ❤️. Ctrl+Shift+J otevře výběr emoji.

## Komentáře

Viditelný text %%skrytý inline komentář%% pokračuje.

%%
Skrytý blokový komentář
přes více řádků.
%%

## Callouty

> [!note]
> Poznámka.

> [!tip] Vlastní titulek
> Tip s vlastním titulkem.

> [!warning]- Sbalený callout
> Obsah je ve výchozím stavu sbalený.

> [!danger]+ Rozbalený callout
> Obsah je ve výchozím stavu rozbalený.

> [!info] Vnořený
> > [!question] Uvnitř
> > Callout v calloutu.
