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
