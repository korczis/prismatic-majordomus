# **Prismatic Majordomus: aktuální GitHub review**

**16. prosince 2026 | Architektura, delivery, technický dluh a produktová připravenost**

Majordomus se profiluje stále jednoznačněji jako **řídicí, koordinační a verifikační vrstva pro agentní vývoj softwaru**, nikoliv jako další AI coding agent.

Nejdůležitější architektonické rozhodnutí zůstává správné: LLM vykonává práci, ale není autoritou rozhodující o její správnosti. Tou má být repozitář, jeho politika, kontrakty a ověřitelné důkazy.

## **1. Stav projektu v číslech**

Git commity

# **6 461**

Milestones v roadmapě

# **124**

Dokončené interní issues

# **473**

GitHub stars

# **1**

### **Distribuce interního work graphu**

Dokončeno

473 · 32.0 %

Připraveno

449 · 30.4 %

Blokováno

524 · 35.4 %

Aktivní

5 · 0.3 %

Verifikace

3 · 0.2 %

Zrušeno

25 · 1.7 %

Celkem 1 479 interních issues. Publikovaný snapshot 8ded34f7e90 z 14. prosince 2026.

Zdroje: [GitHub](https://github.com/korczis/prismatic-majordomus?utm_source=chatgpt.com) a [odvozená roadmapa](https://majordomus.dev/roadmap/?utm_source=chatgpt.com).&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



Znepokojivý není samotný rozsah backlogu. Je to poměr mezi 973 připravenými či blokovanými úkoly a pouhými pěti aktivními.

To naznačuje, že další rozšiřování specifikací nemusí být momentálně nejvýnosnější investicí času.

## **2. Kam se architektura posunula**

Aktuální README již popisuje automatické aktualizace, automatické mesh discovery pro autorizované stroje, scoped context, integration queue a odvozené vizualizace. To jsou přesně oblasti, které dříve představovaly zásadní architektonické tření.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub



### **Architektonická syntéza Majordomusu**

Konceptuální model, nikoliv doslovný diagram Rust modulů

Podstatou není žádný jednotlivý box. Podstatou je jejich propojení.

Majordomus má ambici propojit to, co člověk požaduje, s tím, co agent skutečně udělal, co repozitář dovoluje a co lze nezávisle ověřit.

### **Nejzajímavější deklarované schopnosti**

| Oblast            | Význam                                                    |
| ----------------- | --------------------------------------------------------- |
| Self-update       | Automatická distribuce nových verzí na zapojené stroje    |
| Mesh discovery    | Omezení manuální konfigurace peerů                        |
| Scoped context    | Kontext podle hierarchie a rozsahu práce                  |
| Finish contract   | Agent nemůže sám autoritativně prohlásit práci za hotovou |
| Work graph        | Odvozování pořadí práce z DAG                             |
| Evidence graph    | Propojování tvrzení, implementací a testů                 |
| Derived surfaces  | Publikace stavu projektu do více rozhraní                 |
| Integration queue | Kontrolované začleňování výsledků paralelní práce         |

Architektonicky je to výrazně zajímavější než samotná dlouhodobá paměť nebo orchestrace agentů. Je to pokus o uzavřenou regulační smyčku nad celým životním cyklem vývoje.

## **3. Kritická místa**

Tady už přestává být architektura důvodem k oslavám a začíná být předmětem auditu.

Revision-bound test evidence

**21/39**

54 % dokončeno. Zásadní pro důvěryhodnost všech deklarovaných schopností.

Adopter upgrades

**20/32**

63 % dokončeno. Zásadní pro nasazování mimo vlastní ekosystém.

GitHub work graph projection

**14/16**

88 % dokončeno. Dvě zbývající blokované položky.

Durable worker attribution

**3/7**

43 % dokončeno. Provenance a odpovědnost pracovníků.

Revision-bound quality review

**0/13**

Dosud žádná dokončená položka tohoto milníku.

Stavy vycházejí z publikované roadmapy.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://majordomus.dev\&sz=32)

Prismatic Majordomus



### **Největší paradox**

Buduješ systém, který má vyžadovat důkazy o dokončení práce, ale samotná infrastruktura pro evidenci těchto důkazů stále není kompletní.

Právě proto bych nyní upřednostnil její dokončení před přidáváním dalších schopností. Každá nová schopnost totiž zvětšuje množství věcí, jejichž správnost musí Majordomus umět prokázat.

## **4. Strategické hodnocení**

Moje orientační expertní hodnocení, nikoliv naměřený benchmark

Architektonická vize

9.5/10

Originalita přístupu

9.2/10

Governance design

9.0/10

Technologická synergie

9.1/10

Doloženost schopností

6.5/10

Produktová jednoduchost

5.0/10

Delivery disciplína

5.8/10

Veřejná trakce

1.5/10

### **Co považuji za největší konkurenční výhodu**

Kombinaci následujících principů:

- **IDD:** práce odvozená od explicitního intentu.
- **Governance:** pravidla nezávislá na konkrétním LLM.
- **Epistemická vrstva:** rozlišování tvrzení, skutečnosti a důkazu.
- **Derived architecture:** více rozhraní nad jedním kanonickým modelem.
- **Distributed execution:** koordinace agentů, sessions a strojů.
- **Dogfooding:** aplikování vlastních pravidel na vývoj samotného Majordomusu.

Jednotlivě nejsou všechny tyto principy unikátní. Jejich důsledná integrace však může být velmi silným diferenciátorem.

## **5. Co bych nyní dělal**

Žádná další velká architektonická expanze. Konsolidace.

| Priorita | Oblast    | Požadovaný výsledek                                            |
| -------- | --------- | -------------------------------------------------------------- |
| P0       | Evidence  | Každé garantované tvrzení má reprodukovatelný důkaz            |
| P0       | Mesh      | Automatické připojení, restart, recovery a upgrade ověřené E2E |
| P0       | Delivery  | Prokazatelná cesta od intentu po nasazení                      |
| P1       | Backlog   | Odstranění duplicit, prioritizace blokujících závislostí       |
| P1       | DoD       | Jednotný vynutitelný kontrakt dokončení                        |
| P1       | Adoption  | Instalace a použití v cizím repozitáři                         |
| P2       | Economics | Měřitelné úspory tokenů, času a nákladů                        |
| P2       | Produkt   | Reprodukovatelné demo s minimální vstupní bariérou             |

### **Jeden rozhodující end-to-end scénář**

1. Čistý stroj a nový GitHub repozitář.
2. Instalace Majordomusu a inicializace `.ai/`.
3. Zadání lidského intentu v IDE.
4. Odvození specifikace, milestone, issues a DoD.
5. Automatické připojení více agentů přes mesh.
6. Paralelní realizace, adversarial review a testování.
7. Verifikace, integrace, release a deployment.
8. Publikace důkazů, dokumentace a ekonomiky celé operace.

Tento scénář musí být automatizovaný, opakovatelný a měřitelný. Bez ručního zachraňování, bez speciálních podmínek na tvém notebooku, bez předstírání úspěchu.

Jakmile jej Majordomus spolehlivě zvládne, máš nejen demo, ale také integrační benchmark prakticky celého produktu.

## **6. Celkový verdikt**

Majordomus má potenciál stát se něčím podstatně zajímavějším než frameworkem pro AI agenty.

**Vývojovým control plane, který odděluje inteligenci vykonávající práci od autority ověřující její výsledek.**

Největší riziko už podle mě není nedostatek nápadů ani architektonická slepá ulička. Je jím nekontrolovaná šířka projektu.

Máš 124 milníků. Téměř tisíc připravených nebo blokovaných úkolů. Další geniální subsystém opravdu není to, co teď nutně potřebuješ.

Potřebuješ uzavřít smyčku:

**Intent → Execution → Evidence → Integration → Deployment → Measurement.**

A následně ji nechat Majordomus opakovat nad sebou samým i nad cizími projekty.

**Omezení tohoto review:** Ověřil jsem veřejný GitHub README a publikovanou roadmapu. Nepodařilo se mi získat aktuální HEAD SHA, detail posledních commitů, jejich diffy ani živé výsledky CI. Roadmapa je z 14. prosince. Proto jde o architektonické a strategické review dostupného stavu, nikoliv kompletní audit změn za posledních 48 hodin. Deklarované schopnosti nepovažuji automaticky za nezávisle ověřené implementace.
