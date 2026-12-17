# 0053: Vodorovný posun jednotlivých tabulek a bloků kódu

- **Stav:** Přijato (2026-12-17)
- **Datum:** 2026-12-17
- **Souvisí:** [0003](0003-iced-jako-ui-framework.md), issue #235 (krok 2), #207

## Kontext

Při zapnutém zalamování se široká tabulka nebo dlouhý řádek kódu zalomí. Tabulka se tím rozpadne
a kód je hůř čitelný. Volba „Zalamování řádků“ (#235, krok 1) vypne zalamování celého editoru, pak
se ale nezalamuje ani běžný text.

cosmic-text nastavuje zalamování (`Buffer::set_wrap`) i vodorovný posun (`Scroll::horizontal`)
pro celou sazbu. Rozložení řádku (`BufferLine::layout`) si řádek drží v mezipaměti, dokud se
nezmění. Upravit už hotové rozložení (posunout znaky) API nedovolí.

Zvažované cesty:

1. Vlastní `Buffer` pro každou tabulku a blok kódu. Kurzor, výběr, hledání a dekorace by se musely
   mapovat přes dvě sazby.
2. Celý editor bez zalamování. To je hotové jako volba z kroku 1.
3. Jedna sazba, v ní řádky tabulek a kódu rozložené bez zalamování, posun jen při kreslení.

## Rozhodnutí

Varianta 3.

- **Sazba:** po každé úpravě sazby (`EditorState::with_buffer`) dostanou viditelné řádky tabulek
  a bloků kódu rozložení bez omezení šířky (`BufferLine::layout(…, None, Wrap::None, …)`). Řádek,
  který do bloku už nepatří a je širší než editor, rozložení zahodí a příště se zase zalomí.
  Sazba zůstává v přirozených souřadnicích, klik a pohyb kurzoru jdou přes ni beze změny.
- **Pás bloku:** souvislé řádky jednoho bloku tvoří pás. Každý pás má vlastní posun v pixelech
  (`BlockScroll`, klíčem je první řádek bloku).
- **Kreslení:** pásy se kreslí zvlášť. Mimo pásy se sazba kreslí s ořezem na úseky mezi nimi. Každý
  pás se kreslí z téže sazby, posunutý o svůj posun a oříznutý na svůj obdélník. Druhá sazba
  nevzniká.
- **Souřadnice:** obdélníky, které leží v pásu (kurzor, výběr, nálezy, podbarvení, pravopis,
  mřížka tabulky), se posunou o posun pásu a oříznou na jeho šířku. Bod z myši nebo dotyku
  v pásu se před hledáním v sazbě posune zpět.
- **Ovládání:** Shift+kolečko a vodorovné kolečko touchpadu nad pásem posunou jen ten pás. Pohyb
  kurzoru a psaní posunou pás tak, aby kurzor zůstal vidět. Pás, který se nevejde, má dole tenký
  ukazatel polohy.
- Bez zalamování (volba z kroku 1) se pásy nepoužijí, posouvá se celý editor.

## Důsledky

- Tabulka a kód se při zapnutém zalamování nerozpadnou; ostatní text se dál zalamuje.
- Každá úprava sazby navíc znovu rozloží viditelné řádky bloků. Tvary znaků zůstávají
  v mezipaměti, takže jde jen o rozmístění několika desítek řádků.
- Každý pás znamená jedno kreslení sazby navíc (`fill_raw` s jiným ořezem).
- Kód, který kreslí obdélníky do editoru, musí obdélníky v pásech posouvat (`EditorState::place`).
  Nový druh obdélníku bez toho by se v posunutém pásu kreslil na špatném místě.
