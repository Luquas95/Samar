# Mermaid

Typy seřazené podle četnosti ve vaultu autora.

## flowchart

```mermaid
flowchart TD
    A[Start] --> B{Rozhodnutí}
    B -->|Ano| C[Akce]
    B -->|Ne| D((Konec))
    C --> E[(Databáze)]
    subgraph Skupina
        C
        E
    end
```

## sequenceDiagram

```mermaid
sequenceDiagram
    participant U as Uživatel
    participant S as Samar
    U->>S: Otevři poznámku
    S-->>U: Obsah
    Note over U,S: Poznámka přes oba
    alt nalezeno
        S->>U: Zobraz
    else nenalezeno
        S->>U: Chyba
    end
```

## classDiagram

```mermaid
classDiagram
    class Vault {
        +PathBuf root
        +open(path) Vault
    }
    class Note {
        +String title
        +Vec~Tag~ tags
    }
    Vault "1" --> "*" Note : obsahuje
```

## erDiagram

```mermaid
erDiagram
    FILE ||--o{ LINK : "zdroj"
    FILE ||--o{ TAG : "má"
    FILE {
        int id PK
        string path
    }
```

## architecture-beta

```mermaid
architecture-beta
    group app(cloud)[Samar]
    service ui(server)[UI] in app
    service index(database)[Index] in app
    ui:R -- L:index
```

## C4Context

```mermaid
C4Context
    title Kontext Samaru
    Person(user, "Uživatel")
    System(samar, "Samar", "Poznámky v Markdownu")
    System_Ext(nc, "Nextcloud", "Synchronizace")
    Rel(user, samar, "Píše poznámky")
    Rel(samar, nc, "WebDAV")
```

## C4Container

```mermaid
C4Container
    title Kontejnery
    Container(app, "samar-app", "Rust, Iced")
    ContainerDb(db, "index.sqlite", "SQLite")
    Rel(app, db, "čte/zapisuje")
```

## C4Component

```mermaid
C4Component
    title Komponenty
    Component(editor, "samar-editor", "Rust")
    Component(md, "samar-md", "Rust")
    Rel(editor, md, "parsuje")
```

## Konfigurace přes init

```mermaid
%%{init: {"theme": "dark"}}%%
flowchart LR
    A --> B
```

## flowchart: tvary, hrany a styly

```mermaid
flowchart LR
    A[Obdélník] --> B(Kulatý) --> C([Stadion]) --> D[[Podprogram]]
    E[(Databáze)] -.-> F((Kruh))
    F ==> G{Podmínka}
    G -->|ano| H{{Šestiúhelník}}
    G -- ne --> I[/Šikmý/]
    A & B --> J>Prapor]
    classDef zelena fill:#003300,stroke:#00ff00,color:#00ff00
    class A zelena
    linkStyle 0 stroke:#00ff00,stroke-width:3px
```

## stateDiagram

```mermaid
stateDiagram-v2
    [*] --> Nečinný
    Nečinný --> Práce : start
    state Práce {
        [*] --> Běží
        Běží --> Pozastaveno : pauza
        Pozastaveno --> Běží : pokračuj
    }
    Práce --> [*] : hotovo
    note right of Nečinný : čeká na vstup
```

## pie

```mermaid
pie showData title Poměr bloků ve vaultu
    "flowchart" : 150
    "sequenceDiagram" : 70
    "classDiagram" : 30
    "ostatní" : 56
```

## gantt

```mermaid
gantt
    title Plán fáze 6
    dateFormat YYYY-MM-DD
    section Mermaid
    Parsery a layout :done, a1, 2026-11-16, 7d
    Renderer v editoru :active, a2, after a1, 5d
    Export SVG a PNG :crit, a3, after a2, 3d
    Vydání :milestone, m1, 2026-12-05, 0d
    section Další
    Graf odkazů :2026-12-06, 14d
```

## timeline

```mermaid
timeline
    title Historie Samaru
    section Základ
        2026-10 : Rozhodnutí o Rustu : Iced
        2026-11 : Wasm rozšíření : Matematika
    section Renderery
        2026-11 : Mermaid
                : Export SVG
```

## mindmap

```mermaid
mindmap
  root((Samar))
    Editor
      Live Preview
      Zdroj
    Renderery
      Mermaid
      Matematika
    Moduly
      Úkoly
      Kalendář
    Index
```

## Zatím nepodporované typy

Zůstanou ve zdroji jako kód (viz ADR 0034).

```mermaid
journey
    title Pracovní den
    section Ráno
      Káva: 5: Já
```
