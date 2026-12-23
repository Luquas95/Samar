# Zabezpečení

## Nahlášení zranitelnosti

Zranitelnost prosím nehlaste přes veřejné issue. Použijte soukromé hlášení na GitHubu:
na kartě **Security** tohoto repozitáře zvolte **Report a vulnerability**. Hlášení uvidí
jen správci repozitáře.

Do hlášení napište:

- verzi Samaru a systém, na kterém se chyba projevuje,
- postup, kterým ji lze zopakovat (ideálně s ukázkovou poznámkou nebo vaultem),
- jaký má dopad.

## Podporované verze

Opravy dostává poslední vydaná verze a větev `main`.

## Rozsah

Samar pracuje s místními soubory a obsah poznámek považuje za nedůvěryhodný vstup. Za
zranitelnost se považuje hlavně:

- spuštění kódu nebo zápis mimo vault po otevření poznámky, vaultu nebo přílohy,
- únik ze sandboxu skriptů (QuickJS) a rozšíření (Wasm),
- únik obsahu vaultu po síti bez vědomí uživatele.
