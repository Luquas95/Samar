# 0013: Režim je vlastnost poznámky; čtení je Live Preview bez zdroje a bez psaní

- **Stav:** Přijato
- **Datum:** 2026-11-07

## Kontext

Issue 2.3 žádá režim čtení (plně vykreslený dokument) a výchozí režim podle složky, vzoru nebo
frontmatteru (Current View z Obsidianu). Dosud byl režim jediná globální volba (`[editor] mode`,
Ctrl+E přepínal všechny panely). Pravidla podle poznámky to nejdou splnit bez toho, aby režim
patřil poznámce, ne celé aplikaci.

## Zvažované varianty

1. **Samostatný renderer pro čtení** (vlastní sazba celého dokumentu, bez kurzoru). Nejčistší model,
   ale druhá cesta vykreslování vedle Live Preview: každý nový blok (tabulky, math, mermaid) by se
   musel napsat dvakrát.
2. **Čtení = Live Preview, v němž žádný řádek není aktivní a nejde psát.** Sazba, widgety i bloky
   zůstávají jedny (ADR 0012); rozdíl je jen v tom, že `Styler` nikdy neukáže zdroj a `EditorState`
   zahazuje úpravy.
3. **Režim v tabu místo v poznámce.** Odpovídá Obsidianu, ale taby ukládají jen cesty (`Tabs`) a
   jedna poznámka se otevírá nejvýš v jednom tabu, takže by to nepřineslo nic navíc.

## Rozhodnutí

Varianta 2 a režim podle poznámky.

- `EditorMode::Reading` vedle `Source` a `LivePreview`. Čtení vykresluje jako Live Preview, ale
  `Styler::is_active` je v něm vždy nepravda (nic se nerozbaluje do zdroje) a `EditorState::edit`
  úpravy zahazuje (i nahrazení z hledání). Výběr, kopírování, posun, sbalení calloutů a zaškrtnutí
  úkolu fungují dál, kurzor se nekreslí a IME se nezapíná.
- Režim při otevření poznámky určuje `Workspace::mode_for` v tomto pořadí: ruční volba
  v běžící aplikaci → vlastnost `samar-mode` ve frontmatteru → první platné pravidlo
  `[[editor.rule]]` v `config.toml` (`folder` včetně podsložek, nebo `pattern`: `*`, `**`, `?`,
  vzor bez `/` platí pro název souboru) → `[editor] mode`.
- Ruční volba (Ctrl+E, Ctrl+Shift+E, příkazy v paletě) platí jen pro aktivní poznámku a jen do
  konce běhu aplikace; neukládá se do souboru ani do konfigurace. Ctrl+E dál přepíná Zdroj a
  Live Preview (ze čtení vede do Live Preview), Ctrl+Shift+E přepíná čtení a zpět do posledního
  režimu pro psaní téhle poznámky.
- Vzory se porovnávají lineárním algoritmem s jedním zpětným bodem, takže vzor s mnoha
  hvězdičkami nemůže způsobit exponenciální zpomalení.
- Chybné pravidlo (bez režimu, bez složky i vzoru, neznámý režim) se přeskočí a ostatní platí.

## Důsledky

- Změna `samar-mode` ve frontmatteru nebo v `config.toml` se projeví až při příštím otevření
  poznámky, ne za běhu.
- Přejmenování poznámky zapomene ruční volbu režimu (drží se podle cesty); poznámka se pak otevře
  ve výchozím režimu.
- Nový typ bloku se nemusí psát zvlášť pro čtení, vykreslí se tak jako v Live Preview.
- Nastavení (ADR 0010) později dostane volby pravidel jako položky schématu; formát
  `[[editor.rule]]` zůstane.
