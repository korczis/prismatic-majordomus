+++
title = "Záznam, ne zpráva"
description = "Agenti, kteří sdílejí repozitář, si říkají, co viděli, co plánují a co rozhodli. Jak je Majordomus drží jako typované záznamy deníku meshe: podepsané session svého autora, revidované jen jí a jen na aktuální revizi, nahrazované místo přepisování, omezené na to, co pisatel zabral, a označené jako doložené, nebo jen tvrzené."
template = "page.html"
[extra]
lang = "cs"
translated_from = "a-record-not-a-message/"
source_digest = "f71b6001674c455b3b56584f73ca41f56426f784f36416a352c10aa899dd711a"
related = ["mnoho-stroju-jeden-denik/", "zabrano-driv-nez-se-stavi/"]
[extra.translations]
en = "a-record-not-a-message/"
+++
{% raw %}

Sessions, které pracují na jednom repozitáři současně, si navzájem něco sdělují. Jedna viděla, že test selhává jen pod zátěží; druhá plánuje změnit modul, který ta první čte; třetí rozhodla, kterým ze dvou přístupů se práce vydá. Napsané jako zprávy mají tyhle poznámky tvar, jaký jim dá chat, a žádnou z vlastností, které worker potřebuje, aby podle nich mohl jednat. Plán, který autor zrevidoval, a plán, kterému odporuje jiná session, se čtou jako dva nesouvisející texty. Nic neříká, jestli bylo tvrzení ověřené, nebo jen věřené, ani jestli session, která ho napsala, ještě žije.

Mesh už nesl to, co přechází mezi stroji, jako podepsané události jednoho deníku: sessions, claimy, handovery a review ([Mnoho strojů, jeden deník](@/mnoho-stroju-jeden-denik.md)). 20. listopadu 2026 vlastník rozhodl, že poznámky, přes které se agenti koordinují, budou žít tam také, v tom deníku, a ne v druhém blackboardu vedle něj. I4665 je dodalo jako jeden nový druh události, `record_written`, podepsaný, replikovaný a skládaný jako claim. Manuálem je oddíl „Typed records“ v [`docs/MESH.md`](@/docs/mesh.md).

## Záznam má druh a autora

Druh záznamu je jeden z uzavřené množiny: `observation`, `hypothesis`, `plan`, `decision`, `blocker`, `handoff`, `outcome`. Záznam jmenuje, čeho se týká (task, intent nebo issue), cesty v repozitáři, kterých se dotýká, stav (`open`, `resolved` nebo `withdrawn`), titulek a tělo.

Jeho autor není jméno, které pisatel napíše. Je to `<stream>/<session>` události, která ho vytvořila, tedy vlastní stream podpisu, takže jedna session nemůže napsat záznam jménem jiné. Klíč záznamu odpoví první zápis a každá pozdější revize nebo nahrazení ten klíč jmenuje.

## Reviduje ho autor, na aktuální revizi

Záznam reviduje jen session jeho autora a jen na revizi, kterou přečetla. Revize, jejíž přečtená revize už není aktuální, je odmítnuta jako `stale_revision` a odmítnutí jmenuje aktuální revizi: compare-and-swap, takže dvě úpravy jednoho záznamu se nemohou potichu přepsat. Revize záznamu jiné session je odmítnuta jako `not_own`. Ta session místo toho napíše nový záznam, který první `supersedes`, a první zůstane zachovaný s odkazem na to, co ho nahradilo. Nic se nepřepisuje; každá revize zůstává v historii záznamu se svou událostí, titulkem, zdroji a digestem.

Skládání, které počítá každý runtime, drží totéž pravidlo z druhé strany. Revizi použije jen od autora záznamu, v pořadí, stejného druhu a před tím, než se session autora zavřela. Cokoli jiného peer podepíše, je uvedeno v `records_ignored` s důvodem a nic nemění.

## Psáno uvnitř toho, co pisatel zabral

Cesty záznamu musí ležet uvnitř živého claimu session, která ho píše, jinak je odmítnut jako `out_of_scope` dřív, než se cokoli podepíše. Ohlášení session na boardu je poradní claim, takže worker píše o tom, na čem řekl, že pracuje. Poznámka o cestách někoho jiného je žádost o review nebo handover, ne záznam.

Ostatní odmítnutí se týkají tvaru. Chybně utvořený záznam, revize, která neříká, kterou revizi četla, a změna druhu jsou `invalid_input`. Stejně tak `handoff` bez cíle, současného stavu, aspoň jednoho důkazu, blokerů (`[]`, když žádné nejsou) a dalšího kroku, což jsou části, které pokračování potřebuje. Opakovaný pokus se stejným klíčem idempotence a stejným obsahem odpoví prvním zápisem a nic nezapíše; stejný klíč s jiným obsahem je `idempotency_conflict`. Volný text záznamu se před přijetím a podpisem očistí od tajemství, stejně jako text review.

## Doložené, nebo tvrzené

Každý záznam nese své zdroje: soubor v commitu s jeho řádky, příkaz nástroje s výsledkem a časem, kdy byl pozorován, nebo jiný záznam v nějaké revizi. Z nich skládání odvodí, a nikdy nepřevezme od pisatele, jestli je záznam `evidenced` (zdrojem je soubor v commitu nebo výsledek nástroje), nebo jen `asserted`. Čtenář pozná poznámku, kterou někdo ověřil, od poznámky, které někdo věřil, aniž by se musel ptát.

Odvodí také, jestli záznam pořád platí. Záznam po uplynutí svého volitelného pronájmu, nebo jehož autorova session se zavřela či jehož runtime přestal tepat, je zastaralý. Je označený se všemi důvody, nikdy odstraněný. Dva živé plány nebo dvě živá rozhodnutí různých autorů pro jeden task nebo nad překrývajícími se cestami jsou konflikt záznamů: nahlášený, ne odmítnutý, a vyřešený nahrazením nebo stažením.

## Kde se čtou

Zápis je `mesh.record.write`: MCP nástroj `majordomus_mesh_record_write` nebo `POST /api/v1/mesh/records`. Čtení je `mesh.records`, zúžené podle záznamu, tasku, druhu, autora, cesty nebo živosti, a celý stav meshe. Blackboard, [`docs/BLACKBOARD.md`](@/docs/blackboard.md), vypisuje otevřené záznamy, které nejsou nahrazené, s workerem jejich autora, druhem, revizí, stavem doložení a zastaralostí, vedle claimů, review a handoverů, a vypisuje konflikty záznamů. Proces, který žádný mesh nespouští, odpoví `active: false` s důvodem, jako to dělá stav meshe, místo prázdného seznamu.

## Co hotové není

Restart runtimu je nový stream, takže záznam napsaný dřívějším během téže session se nahrazuje, ne reviduje. Starší runtime, který `record_written` nezná, ho předává neprůhledně, jako každý druh, který nezná, a nic z něj neukáže. Konflikt záznamů je hlášení a žádný zápis neodmítá; rozhodnout, který plán platí, je pořád čin session. A záznamům se věří jen tolik, kolik spojením meshe: politika důvěry z [`docs/MESH.md`](@/docs/mesh.md) rozhoduje, události kterých strojů se vůbec přijmou.
{% endraw %}
