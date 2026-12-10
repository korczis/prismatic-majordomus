+++
title = "Pushni klíč a otevřou se všechny stroje"
description = "SSH přístup mezi stroji meshe žil v ručně upravovaném ~/.ssh každého stroje a rozbíjel se stroj po stroji. Jak Majordomus nyní deklaruje klíče a uzly jednou v repozitáři, čte je jen z trunku a nechává každý uzel, aby je do hodiny uplatnil sám."
template = "page.html"
[extra]
lang = "cs"
translated_from = "push-a-key-every-machine-opens/"
source_digest = "37faae0353299268945fdfbc846231bf2f636945a43c6553c1c2b3fbf243bf40"
related = ["mnoho-stroju-jeden-denik/"]
[extra.translations]
en = "push-a-key-every-machine-opens/"
+++
{% raw %}

Večer 10. prosince 2026 ukazoval mesh monitor vlastníka šest strojů, všechny propojené a na stejném vydání. Dva řádky měly místo zátěže varování: `host key unknown` u jednoho MacBooku a `key refused` u iMacu. Oba stroje běžely a oba přijímaly sdílený klíč clusteru. Monitor je vytáčel jejich jmény v tailnetu a `~/.ssh` stroje, na kterém běžel, neznal ani jedno.

V samotném meshi nebylo rozbité nic. Jeho spojení podepisují klíče uzlů, které repozitář vypisuje v `trust.allow`, a ty byly v pořádku. Rozbité bylo všechno kolem, co se ke stroji dostává přes `ssh`: sonda monitoru, offloadovaný build, upgrade hubu. Ten přístup žil v šesti ručně upravovaných kopiích `~/.ssh` a každé přejmenování, nový stroj nebo vyměněný klíč rozbil jeden stroj po druhém a našel ho ten, kdo ho zrovna vytáčel. Vlastník ten večer odpověděl jednou větou: veřejné klíče patří do repozitáře, těsně napojené na příkazovou řádku meshe, načítané automaticky, aby stačilo pushnout veřejný klíč. Issue I5130 je to, čím se ta věta stala.

## Dva druhy souborů

Repozitář to teď říká jednou, pod `.ai/repo/mesh/ssh/`:

<div class="overflow-x-auto" tabindex="0">

| soubor | obsahuje | účinek |
|---|---|---|
| `keys/<label>.pub` | jeden veřejný klíč OpenSSH, bez voleb | přijme ho každý uzel; smazání souboru ho odvolá |
| `hosts/<name>.yaml` | jméno uzlu v tailnetu, aliasy, id uzlu, adresu, další adresy, login a veřejné klíče hostitele | každý uzel zná jeho klíče hostitele pod každým jménem a adresou a `ssh <name>` se k němu dostane |

</div>


Soubor na klíč a soubor na uzel je to, co dělá z „pushni klíč“ doslovnou věc: udělit přístup znamená přidat soubor, odvolat ho znamená soubor smazat a review vidí přesně jednu změnu.

## Uděluje jen trunk

`majordomus mesh ssh` čte ty soubory z trunku, nikdy z pracovního stromu. Větev nebo necommitnutý klíč neuděluje nic; příkaz ho vypíše jako čekající, takže co by merge udělil nebo odvolal, je vidět dřív, než se mergne. Je to stejné pravidlo, jaké mesh už uplatňuje na vlastní deklaraci: pracovní strom smí důvěru zúžit, nikdy rozšířit.

Každý soubor se zkontroluje dřív, než začne platit. Klíč musí být jeden klíč přijímaného typu, jehož tělo se dekóduje na tentýž typ, bez voleb. Jména a adresy uzlu nesmí obsahovat zástupný znak, mezeru ani nic, čím by se dalo vylomit z řádku konfigurace, a uzel musí deklarovat klíč hostitele. Soubor, který neprojde, je jmenován i s důvodem a neuplatní nic.

## Čtyři soubory, spravované bloky

To, co z trunku plyne pro jeden stroj, jsou čtyři soubory jeho `~/.ssh`: spravovaný blok v `authorized_keys`, spravovaný blok v `known_hosts`, generovaný `config.d/majordomus-mesh` s jedním `Host` na uzel a jeden řádek `Include` na začátku `config`. `majordomus mesh ssh apply` je zapíše a mimo bloky nesáhne na nic. Druhé spuštění nezapíše nic.

## Nikdo se nikam nepřihlašuje

Každý uzel už spouští hodinovou aktualizaci hubu. Jejím posledním krokem je nyní `majordomus mesh ssh apply --fetch`: stáhne trunk a uplatní ho. Klíč mergnutý v poledne je v `authorized_keys` každého uzlu do jedné hodiny a uzel mergnutý v poledne je do té doby dosažitelný svým jménem z každého jiného uzlu. Nový stroj se deklaruje tak, že se na něm spustí `majordomus mesh ssh enrol`, který zapíše jeho soubor hostitele a jeho veřejný klíč, a ty dva soubory se commitnou a mergnou.

Obrazovka Mesh v UI kreslí deklaraci jako graf klíčů a uzlů, pod ním matici klíčů a uzlů, stav souborů tohoto stroje a další krok. Manuálem je oddíl „SSH between the nodes“ dokumentace meshe a pravidlo, které to drží, je [project.mesh-ssh-access-is-declared-once](@/rules/project-mesh-ssh-access-is-declared-once-1.md).
{% endraw %}
