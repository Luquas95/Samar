# Přílohy

Obrázek ze schránky (Ctrl+V bez textu ve schránce) a soubor přetažený do poznámky se uloží do
složky příloh a na místo se vloží odkaz. Složku nastavuje **Nastavení → Soubory → Složka příloh**
(`[attachments] folder`); prázdná volba převezme `attachmentFolderPath` z `.obsidian/app.json`,
jinak platí `Přílohy`.

Příloha ve vaultu: ![[ukazka.png]]

Příloha jako Markdown: ![Ukázka](Přílohy/ukazka.png)

Panel „Odchozí odkazy“ u obou ukazuje cíl `Přílohy/ukazka.png`, ne „(neexistuje)“.

Obrázek z internetu se ukáže jen se zapnutou volbou **Stahovat obrázky z internetu**
(`images.network`, globální nastavení):

![Obrázek z internetu](https://upload.wikimedia.org/wikipedia/commons/4/47/PNG_transparency_demonstration_1.png)

Soubor přetažený do stromu se zkopíruje do složky pod ukazatelem. Strom ukazuje i obrázky, zvuk
a video; při mazání složky upozorní na soubory, které neukazuje.
