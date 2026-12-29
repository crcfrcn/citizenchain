<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="Sprache"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="../en/README.md" lang="en" hreflang="en">English</a> · <a href="../de/README.md" lang="de" hreflang="de"><strong>Deutsch ✓</strong></a> · <a href="../fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es">Español</a> · <a href="../it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="../pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="../vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="CitizenChain-Logo">
</p>

# CitizenChain

**-Bürger beteiligen sich an der Governance, Regeln werden durch Protokolle umgesetzt und eine überprüfbare Asset-Interoperabilität wird zwischen unabhängigen nationalen Ketten erreicht.**

CitizenChain ist ein souveränes Open-Source-Blockchain-Projekt für Staatsbürgerschaft, digitale Währung und öffentliche Verwaltung. Es schreibt persönliche und institutionelle Identitäten, Arbeitsberechtigungen, Vorschlagsabstimmungen, Vermögensausgaben und Transaktionsregeln in das On-Chain-Protokoll und stellt tatsächliche Verarbeitungseingänge über Knoten und institutionelle Workbench bereit.

Basierend auf dem Konzept „Bürger bauen das Land und Bürger regieren das Land“ schlägt das China Chain-Weißbuch das Ziel vor, eine freie und demokratische Bundesrepublik der chinesischen Nation aufzubauen. Länder können ihre eigenen CitizenChain unabhängig forken, verwalten und veröffentlichen, Verwaltungsbereiche, Institutionen, Abstimmungs-, Währungs- und Gebührenregeln gemäß ihren eigenen nationalen Systemen festlegen und andere nationale Ketten über kompatible Protokolle verbinden.

[Fangen Sie an](#start) · [Knoten deployen](#deploy) bereit · [Erstellen Sie Ihr eigenes Land CitizenChain](#national) · [Technische Architektur](#architecture) · [Dokumentennavigation](#docs)

> In dieser README-Datei werden die Quellcodefunktionen des aktuellen Warehouse vorgestellt. Die tatsächlich verfügbaren Dienste hängen vom Installationspaket, der ausgeführten Runtime, der unterstützenden Wallet-Version und dem On-Chain-Aktivierungsstatus ab. Die Veröffentlichung der Knotensoftware und das Upgrade der On-Chain-Protokolle erfolgen separat.

![OnState behandelt Geschäfte über Knoten, Knoten übernehmen Netzwerk- und Verifizierung, und Laufzeitzeiten führen On-Chain-Regeln aus; Die unterstützende mobile App, das Cold Wallet und das SDK sind jeweils unabhängig voneinander](architecture.svg)

## Beginnen Sie mit Ihrem Ziel

| Was willst du machen? | wo soll ich anfangen? |
|---|---|
| Nutzen Sie Ihr Portemonnaie, überweisen Sie, prüfen Sie Vermögenswerte und handeln Sie | [Laden Sie den Installationsknoten herunter und legen Sie los](#start). für das mobile Endgerät siehe auch [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| Beteiligen Sie sich an der Netzwerksynchronisierung, dem Speichern des Verlaufs oder dem Mining | [Führen Sie einen Knoten aus](#deploy) aus |
| Erledigen Sie Registrierungs-, Organisations-, Stellen- oder Vorschlagsgeschäfte | [Tritt OnState ein](#onstate) ein |
| Ausgabe und Einsatz des CitizenChain des Landes | [Prozess der nationalen Kettenbereitstellung](#national) |
| Verstehen Sie die Philosophie, das Währungssystem und die Governance-Regeln | [Lesen Sie das Weißbuch](../../../CitizenChainWhitepaper.md) |
| Entwickeln Sie Knoten, On-Chain-Module oder institutionelle Geschäfte | [Architektur und Quellcode-Division anzeigen](#architecture) |

## Was möchte CitizenChain erreichen?

| Ziel | So erreichen Sie es |
|---|---|
| Geben Sie den Bürgern eine überprüfbare On-Chain-Identität | Nutzen Sie CID, um Personen und Institutionen zu identifizieren und den verbindlichen Zusammenhang zwischen Identitätsqualifikationen und Signaturkonten aufrechtzuerhalten. |
| Öffentliche Entscheidungen sollen nach offenen Regeln getroffen werden | Die gemeinsame Abstimmungsmaschine verwaltet Vorschläge, Qualifikationen, Bevölkerungsmomentaufnahmen, Stimmenauszählung und Stufenaufstieg, und das Geschäftsmodul führt die Angelegenheiten nach der Verabschiedung aus |
| Sorgen Sie dafür, dass die Organisation klare Berechtigungsgrenzen hat | Bestimmen Sie die Autorität anhand der Institution, der Position, der gültigen Position und des aktuellen Signaturkontos und verwalten Sie mehrere Signaturen von öffentlichen Institutionen, privaten Institutionen bzw. Einzelpersonen. |
| Machen Sie Währungsausgaben und Finanzierungsvorgänge überprüfbar | Die Laufzeit führt Ausgabe-, Vernichtungs-, Gebühren-, Reserve- und Übertragungsregeln aus, und Benutzer fragen die Ergebnisse in der Kette ab |
| Bewahren Sie die Unabhängigkeit jedes Landes und erreichen Sie die Interoperabilität der Vermögenswerte | Jedes Land verfügt über unabhängige Hauptbücher und eine unabhängige Governance, und kettenübergreifende Vermögensnachrichten werden durch CC58-Registrierung, Endgültigkeitszertifizierung und Statuszertifizierung überprüft. |
| Schützen Sie Identitätsinformationen und private Kontoschlüssel | Das Registrierungsbüro führt vollständige Echtnamendateien und zeichnet den erforderlichen Identitätsstatus in der Kette auf; Der private Schlüssel wird vom entsprechenden Signaturgerät verwaltet |

Die lokale Währung von China Chain ist **GMB**, die derzeit in Yuan angezeigt und in Fen (1/100 Yuan) berechnet wird. Pfade wie Gründung, Bürger, Vollknoten, Provinzreservebank und Abwicklungsemission werden jeweils durch die Vereinbarung geregelt; Das System, die Emissionsdetails und die Governance-Schwellenwerte finden Sie im [Weißbuch](../../../CitizenChainWhitepaper.md). Andere nationale Ketten legen ihre eigenen Währungen und Systeme nach ihren eigenen nationalen Regeln fest.

Die nativen Ausgabemechanismen jeder nationalen CitizenChain geben ausschließlich die eigene Landeswährung aus; benutzerdefinierte Token werden darüber nicht ausgegeben. Darstellungen fremder Landeswährungen und LP-Anteile bleiben als Protokollbuchführung erhalten. Die Ausgabe auf externen Chains und Beschränkungen für vertragsbasierte Token werden gesondert entworfen.

<a id="start"></a>

## Loslegen: Herunterladen, synchronisieren, Unternehmen auswählen

### 1. Installieren Sie das Knotenpaket, das zu Ihrem Gerät passt

Öffnen Sie die offizielle Release-Seite [Offizielle Veröffentlichungsseite](https://github.com/crcfrcn/citizenchain/releases) und wählen Sie den Anhang entsprechend dem Plattformnamen und der CPU-Architektur aus. Das Knoteninstallationspaket enthält das Knotenprogramm, das Desktop-Terminal und unterstützende Komponenten, die für OnState erforderlich sind.

| Plattform | CPU-Architektur | Anhang posten |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

Führen Sie das Installationsprogramm im Paket nach der Dekomprimierung unter macOS aus. Führen Sie das Installationsprogramm unter Windows aus; Die Linux-Installation entspricht `.deb`. Die `.wasm`-Datei in der Version `WASM` wird für die On-Chain-Laufzeitbereitstellung verwendet. Für den täglichen Gebrauch wählen Sie bitte das Knoteninstallationspaket in der Tabelle oben aus.

### 2. Starten Sie den Knoten und warten Sie auf die Synchronisierung

Öffnen Sie CitizenChain und bestätigen Sie den Start auf der Startseite von **→ Startknoten**. Überprüfen Sie den Verbindungsstatus, die Blockhöhe und die endgültige Bestätigungshöhe und warten Sie auf die Knotensynchronisierung.

Das Länderlogo oben spiegelt die tatsächliche Laufkette wider; Über das Sprachmenü in der oberen rechten Ecke können Sie die Sprache der Benutzeroberfläche wechseln. Die Software, Kettenvorschriften und lokalen Währungsinformationen von China Chain entsprechen dem CN-Netzwerk.

### 3. Wählen Sie ein Konto aus und wickeln Sie das Geschäft ab

| Desktop-Portal | Hauptoperationen |
|---|---|
| **Home** | Wählen Sie das Transaktions-Wallet aus, sehen Sie sich die Adresse und den Kontostand an und senden Sie Überweisungen in lokaler Währung über diese Kette |
| **Kettenübergreifende Transaktion** | Wählen Sie die empfangende Kette aus, um die Übertragung von Vermögenswerten abzuwickeln, oder wickeln Sie denselben Wallet-Austausch in der aktuellen Haltekette ab. |
| **Transaktionsdatensatz** | Überprüfen Sie nach der Übermittlung den Bestätigungsstatus und die Ausführungsergebnisse |
| **Bergbau** | Überprüfen Sie den Mining-Status und die Rechenleistung des Knotens und konfigurieren Sie die Teilnahmemethode nach Bedarf |
| **National Reserve Committee/Provincial Reserve Committee/Provincial Reserve Bank** | Autorisiertes Personal kümmert sich um die entsprechenden organisatorischen Governance-Dienste |
| **OnState** | Starten und öffnen Sie die institutionelle Geschäftsplattform |
| **Set** | Zeigen Sie die Einstellungen für Knotenmodus, Schlüssel, Prämienkonto und Geräteauthentifizierung an |
| **White Paper / Zivilverfassung** | Lesen Sie die Projektphilosophie und die öffentlichen Regeln |

Das Kaltkonto kann die Adresse in der Wallet-Verwaltung hinzufügen, und **CitizenWallet (CitizenWallet)** scannt die Signaturanforderung, überprüft sie offline und gibt die Signatur zurück; Der Hot-Signatur-Zugang wird gemäß dem bestehenden Gerätezertifizierungsprozess autorisiert. Die Kontoerstellungs-, Import- und Signaturmethoden unterliegen den Funktionen, die von der verwendeten Wallet unterstützt werden, und der On-Chain-Signaturphase.

**Das Erstellen einer Wallet und der Erhalt der Staatsbürgerschaft werden separat behandelt.** Die Bürgerregistrierung erfolgt über ein autorisiertes Registrierungsbüro. Abstimmungsqualifikationen müssen außerdem Regeln wie Identitätsgültigkeit, Kontobindung, Abstimmungsumfang und Vorschlags-Snapshots erfüllen.

### 4. Überprüfen, unterschreiben und sehen Sie sich das Endergebnis an

Überprüfen Sie bei der Verwaltung von Geldern oder Verwaltungsgeschäften die Kette, das Konto, den Zahlungsempfänger, den Betrag, die Gebühr und die spezifische Aktion und befolgen Sie dann die Anweisungen, um die Unterschrift abzuschließen. Überprüfen Sie nach der Übermittlung die Ergebnisse im Transaktionsdatensatz oder auf der Angebotsseite. „Eingereicht“ bedeutet, dass die Transaktion gesendet wurde und die tatsächliche Wirksamkeit von der Ausführung in der Kette und der endgültigen Bestätigung abhängt.

<a id="onstate"></a>

### Institutionelles Personal: Geben Sie OnState ein

Klicken Sie auf dem Knoten **OnState → Start OnState** auf den Seiteneintrag, um die Workbench im Systembrowser zu öffnen. Befolgen Sie bei der ersten Verbindung die Anweisungen der Benutzeroberfläche, um die Einstellungen für die vertrauenswürdige Verbindung abzuschließen, scannen Sie mit Ihrer Brieftasche den QR-Code, um sich anzumelden, und wählen Sie dann die Organisation und Position aus, für die Sie eine gültige Position haben.

| Modul | Hauptzweck |
|---|---|
| Registrierung | Mit dem Unternehmen sind Bürgerregistrierung, elektronischer Reisepass, Organisationsregistrierung, Stellen- und Personalbesetzung usw. verbunden |
| Legislativ-Yuan | Rechtsbibliothek, Gesetzesvorschläge, repräsentative Abstimmungen und Bühnenergebnisse |
| Justiz-Yuan | Organisations-, Positions-, Personal- und Kontenwerkbank, sowie nach Berechtigung geöffnete Geschäftseingänge |
| Private Institutionen | Die Informationen, Positionen, Konten und abgerufenen exklusiven Dienste dieser Organisation |

Die Plattform öffnet Funktionen entsprechend der Autorisierung in der Kette. Die vollständige Real-Name-Datei wird lokal in der Registry gespeichert und alle Änderungen an der Kette werden vom Wallet signiert und von Runtime verifiziert. Einzelheiten finden Sie in der Beschreibung [OnState Erklärung](../../../CitizenChainOnState.md).

## Cross-Chain-Transfer und Austausch im selben Wallet

![Jedes Land unterhält unabhängige CitizenChain und nutzt CC58, um den Peer zu lokalisieren und über Nachrichten und Beweise zu verbinden; Überweisungen und Tauschvorgänge erfolgen getrennt](national-networks.svg)

| | Cross-Chain-Transfer | „Cross-Chain-Austausch“ in der Schnittstelle |
|---|---|---|
| was Sie tun möchten | Übertragen Sie einen Vermögenswert auf ein Empfangskonto in einer anderen Kette | Tauschen Sie eine Währung, die Sie besitzen, gegen eine andere Währung |
| Beispiel | 100 GMB der chinesischen Kette → Zahlungsbrieftasche einer anderen Länderkette | Ich verwende GMB in der aktuellen Kette, um gegen USD-Vermögenswerte einzutauschen, die in der Kette akzeptiert wurden. |
| Erhaltene Vermögenswerte | Behalten Sie die Identität des ursprünglich ausgegebenen Vermögenswerts bei, 100 GMB sind immer noch GMB | Erhalten Sie verschiedene Währungen, der Betrag wird durch das Angebot und das Signaturlimit im Pool bestimmt |
| Ausführungsort | Initiierungskette, Empfangskette, bei Bedarf über die Asset-Ausgabekette | Der AMM-Fondspool der aktuellen Holdingkette wird auf dasselbe Signaturkonto zurückgeführt |
| Prämisse | Kompatible Protokolle, vollständige Registrierung, verfügbare RPCs, Endgültigkeits- und Statuszertifikate | Akzeptierte Vermögenswerte, Fondspools, Liquidität, Salden und effektive Mengengrenzen |

Nach Auswahl der Empfangskette auf der Seite für die kettenübergreifende Übertragung bereitet der Knoten automatisch die erforderliche Registrierung gemäß RPC**der Kette in**CC58 vor. Nachdem der Benutzer eine Transaktionssignatur abgeschlossen hat, stellt der Knoten weiterhin das Zertifikat aus, bestätigt den Eingang und begleicht das Konto. Treten Sie der Emissionskette nur dann bei, wenn eine Teilnahme an der Emissionskette erforderlich ist. Benutzer schließen den Vorgang über die vorhandene Signatur- und Abfrageschnittstelle ab, ohne zusätzliche Relay-Programme auszuführen.

Bei Überweisungen, die abgelehnt werden oder bei Ablauf nicht eingehen, wird der Kapitalbetrag gemäß dem durch das Protokoll überprüften On-Chain-Nachweis zurückerstattet; Die nach erfolgreicher Übermittlung eingezogene Zustellgebühr wird gemäß den ursprünglichen Regeln einbehalten. Wenn das Netzwerk unterbrochen wird oder die Zielkette die endgültige Bestätigung stoppt, muss die Aufgabe immer noch auf überprüfbare Daten warten und das lokale Timing kann das Rückerstattungszertifikat nicht ersetzen. Lassen Sie den Knoten laufen, um die Verarbeitung fortzusetzen. Nach dem Neustart werden die signierten Aufgaben aus dem lokalen persistenten Protokoll wiederhergestellt.

Verwenden Sie zum Umtausch den Kapitalpool und das Angebot der aktuellen Haltekette und Sie müssen den erhaltenen Mindestbetrag oder den ausgegebenen Höchstbetrag bestätigen. Währungsgenauigkeit und Gebühren werden entsprechend der entsprechenden Kette und dem entsprechenden Vermögenswert abgelesen, und der Wechselkurs ändert sich mit der Reserve.

<a id="deploy"></a>

## Führen Sie einen Knoten aus

Stellen Sie eine Verbindung zur bestehenden nationalen Kette her und verwenden Sie das von dieser Kette veröffentlichte Knotenpaket, um die gleiche eingefrorene Kettenregelung **wie** zu erhalten. Um eine neue nationale Kette zu erstellen, schließen Sie zunächst den nationalen Anpassungs- und Erstellungsprozess ](#national) im nächsten Abschnitt von [ ab.

### Desktop-Ausführung

Laden Sie das Installationspaket herunter und starten Sie den Knoten auf der Startseite, um den lokal ausgeführten Prozess aufzurufen. Bereiten Sie die lokale RPC-TLS-Verbindung auf dem Desktop vor. Die anfängliche Synchronisierung erfordert das Herunterladen und Überprüfen der Kettendaten. Die erforderliche Zeit hängt von der historischen Skalierung sowie den Netzwerk- und Festplattenbedingungen ab.

Die Einstellungen bieten zwei Knotenmodi. Die Auswahl wird gespeichert und beim nächsten Knotenstart wirksam.

- **Vollständiges Knotenarchiv (canon, Standard)**: Bewahrt die gesamte kanonische Historie auf und entfernt verworfene Zweige.
- **Beschnittener vollständiger Knoten (pruned)**: Bewahrt die Daten der letzten 64 finalisierten Blöcke auf und spart Speicherplatz.

Interoperabilitätsdienste für vollständige historische Zustandsnachweise sollten Archivknoten verwenden.

### Linux / Ohne Schnittstelle ausführen

Installieren Sie zunächst den offiziellen `.deb`, der der Architektur entspricht, und bereiten Sie die Richtlinie für eingefrorene Ketten und das RPC-TLS-Zertifikat des Netzwerks vor. Befehlszeilen-RPC erfordert die PEM-Zertifikatskette mit dem absoluten Pfad **und dem privaten PKCS#8-DER-Schlüssel**; Informationen zur spezifischen Vorbereitung des Zertifikats finden Sie in der [Implementierungscheckliste Kapitel 5](../../../CitizenChainDeployment.md#chapter-5).

Starten Sie als Nächstes einen Archivsynchronisierungsknoten und deaktivieren Sie das CPU- und GPU-Mining. Ersetzen Sie zunächst die drei `/absolute/path/...` durch Ihre eigenen absoluten Dateipfade und stellen Sie sicher, dass das Datenverzeichnis vom aktuellen Benutzer beschreibbar ist:

```sh
export CC_BASE="$HOME/.local/share"
export CC_SPEC="/absolute/path/citizenchain-cn.json"
export CITIZENCHAIN_RPC_TLS_CERTIFICATE="/absolute/path/rpc-cert.pem"
export CITIZENCHAIN_RPC_TLS_PRIVATE_KEY="/absolute/path/rpc-key.der"

CITIZENCHAIN_HEADLESS=1 citizenchain \
  --chain "$CC_SPEC" \
  --base-path "$CC_BASE" \
  --name citizenchain-cn-node-1 \
  --mining-threads 0 \
  --no-gpu \
  --state-pruning archive \
  --blocks-pruning archive \
  --rpc-port 9944 \
  --rpc-methods Safe \
  --listen-addr /ip4/0.0.0.0/tcp/30333/wss
```

Das Länderverzeichnis für dieses Beispiel ist `$CC_BASE/citizenchain-cn/`. `--base-path` verweist auf das übergeordnete Verzeichnis des Länderverzeichnisses, und die Länder-ID wird durch die Kettenregel bestimmt. Bei längerer Ausführung im Hintergrund werden die überprüften Startparameter, die Umgebung und der laufende Benutzer in den Systemdienst geschrieben und der Dienstmanager überwacht das Beenden und den Neustart.

| Schnittstelle | Standardbeispiel | Zweck |
|---|---|---|
| P2P | `30333`, WSS-Übertragung | Knotenerkennung, Netzwerkverbreitung von Blöcken und Transaktionen |
| Nativer RPC | `https://127.0.0.1:9944` | Client-Abfrage und Transaktionsübermittlung über die TLS-Verbindung des Knotens |
| Externer HTTPS-RPC | Vom Land bereitgestellt und registriert | Stellen Sie kompatiblen Ketten die erforderlichen Abfrage-, Korrekturlese- und Transaktionseinreichungsfunktionen zur Verfügung |
| OnState | Wird von der Plattformseite angezeigt | Institutionelles Geschäftsportal im Browser |

P2P und RPC haben jeweils ihre Verwendungsmöglichkeiten. Das kettenübergreifende Backend lokalisiert den Peer-RPC gemäß CC58, der durch Laufzeitüberprüfung an beiden Enden überprüft wird; Der Methodenumfang, das Zertifikat und die Zugriffsrichtlinie des öffentlichen RPC werden gemäß dem Bereitstellungsdokument konfiguriert.

Nach dem Start prüfen**Tatsächlicher Genesis-Hash, PeerId, Synchronisierungsstatus und endgültige Bestätigungshöhe**. Die Teilnahme an PoW kann den Mining-Thread, das Belohnungskonto und die unterstützte GPU-Konfiguration nach Bedarf anpassen; Der institutionelle Knoten, der für die Endgültigkeitsabstimmung von GRANDPA verantwortlich ist, muss auch seinen autorisierten Schlüssel importieren und die On-Chain-Dienst- und Autoritätskonfiguration abschließen. Gewöhnliche Knoten, die mit dem Netzwerk verbunden sind, erhalten nicht automatisch institutionelle Wahlqualifikationen.

<a id="national"></a>

## Erstellen Sie Ihr eigenes Land CitizenChain

Technische Teams in jedem Land formulieren, entwickeln, erstellen und veröffentlichen unabhängig voneinander Installationspakete. Teilen Sie kompatible Interoperabilitätsprotokolle und behalten Sie gleichzeitig die unabhängige Erstellung, Konten, Hauptbücher und Systeme des Landes bei.

1. **bestimmt das nationale System.** Legen Sie Verwaltungsbereiche, Organisationstypen, Positionen, Positionen, Behörden, Abstimmungsschwellenwerte, Ausgabe, Zerstörung und Sätze fest und bereiten Sie das Weißbuch, die Verfassung und den Inhalt der Organisationsplattform des Landes vor.
2. **Wählen Sie die nationale Identität aus und passen Sie den Code an.** Wählen Sie die CC58-Registrierungsinformationen nach Ländercode aus; Vervollständigen Sie die nationale Anpassung von Geschäftsregeln, Organisationsverzeichnis, Plattform und Tests in Ihrem eigenen Fork.
3. **generiert und friert die Erstellung ein.** bereitet das anfängliche Konto, die Autorität, den öffentlichen Schlüssel und den Kontostand des Landes vor, generiert die Kettenregeln des Landes, überprüft den Erstellungs-Hash und den Statusstamm und verteilt denselben `chains/citizenchain-xx.json` an alle Knoten.
4. **Bereitstellungsknoten und Organisationsplattform.** verwendet unabhängige Datenverzeichnisse, Netzwerkidentitäten, Ports und Zertifikate, um Synchronisierung, Endgültigkeit, Signatur und institutionelle Autoritätsakzeptanz zu vervollständigen.
5. **Registrierung und Akzeptanzinteroperabilität.** Registrieren Sie die inländische Kette und den RPC vollständig in CC58, bestätigen Sie, dass die tatsächlich auf jeder interoperablen Kette laufende Laufzeit kompatible Registrierungen und Protokolle umfasst, und überprüfen Sie kettenübergreifende Übertragungen, Rückerstattungen bei Ablauf und die erforderliche Weiterleitung der Ausstellungskette.
6. **wird unabhängig freigegeben und verwaltet.** speichert den entsprechenden Quellcode, das Knotenpaket, die Laufzeit, die Kettenspezifikation und den Abnahmedatensatz und verarbeitet nachfolgende Upgrades gemäß den nationalen Governance-Regeln.

Der Ländercode ist für die Auswahl des Registrierungsstatus verantwortlich; Verwaltungsregionen, Institutionen, Behörden und Währungssysteme werden weiterhin durch die nationale Umsetzung bestimmt. CC58-Updates werden mit der Bereitstellung der entsprechenden Software und Laufzeit wirksam; Der Zugang zu bestehenden Ketten setzt den Abschluss des Vertrages und den Nachweis der Abnahme voraus. Die Kettenregistrierung ist ein technischer Zugang, und die offizielle Identität und die Bürgerrechte des Landes werden gemäß dem nationalen System bestätigt.

Den vollständigen Änderungspfad, die Erstellungsgenerierung, den Bereitstellungsbefehl und die Akzeptanzschritte finden Sie in der Bereitstellungsliste [CitizenChain Bereitstellungsliste](../../../CitizenChainDeployment.md). Die reservierte `crosschain-relay`-CLI kann für den unabhängigen Betrieb, die Wartung und die Diagnose verwendet werden; Der automatische Verarbeitungspfad aktueller Desktop-Übertragungen ist oben dargestellt.

<a id="architecture"></a>

## Technische Architektur und Quellcode-Arbeitsteilung

### Die vier Hauptkomponenten dieses Repositorys

| Verzeichnis | Betreff | Verantwortlichkeiten und Haupttechnologien |
|---|---|---|
| [`node/`](../../../node/) | Knotenprogrammknoten | Rust, libp2p, RocksDB; PoW-Blockgenerierung, GRANDPA-Finalitätsverkabelung, Verfassungswächter und Knotenwächter; Tauri / React desktop |
| [`runtime/`](../../../runtime/) | Runtime Laufzeit | Basierend auf Polkadot SDK/FRAME, mit WASM zur Implementierung von Identitäts-, Konto-, Vermögenswert-, Emissions-, Institutions-, Abstimmungs-, Gesetzgebungs- und Governance-Regeln |
| [`onstate/`](../../../onstate/) | OnState AufChina | Rust/Axum, PostgreSQL, React; modulare Organisationswerkbank, Login, Geschäftsverwaltung und lokale Datenverwaltung |
| [`onapp/`](../../../onapp/) | On-Chain-Anwendungen OnApp | Gemeinsamer Host, persönliche Anwendung, Arbeitsbereich für private Institutionen und Tuyu-Geschäftsmodule |

PoW ist für die Blockgenerierung verantwortlich und GRANDPA ist für die endgültige Bestätigung verantwortlich. Native Kontotransaktionen übernehmen Signaturregeln entsprechend der On-Chain-Phase: sr25519 und ML-DSA-65 werden in der Genesis-Phase unterstützt, und ML-DSA-65 wird in der Laufzeit verwendet; Wallets und Nodes müssen den Stage-Regeln der Zielkette entsprechen.

Das Projekt ist auch mit Ethereum-kompatiblen Transaktionen und RPC verbunden. Die relevanten Wallets, Vertragstools und Aufrufmethoden müssen die von der aktuellen Laufzeit unterstützten Funktionen prüfen.

### Weiter positionieren und erreichen

```text
citizenchain/
├── node/
│   ├── exchange/               # Chainübergreifende Übertragungen, Tausch und Abfrage der Ausführungsergebnisse
│   │   ├── transfer/           # Gezielte Nachrichtenübermittlung, Zustellnachweis, Abrechnung und Rückerstattungen
│   │   └── exchange/           # Gleicher Wallet-Umtausch und gleiches Angebot der aktuellen Kette
│   ├── frontend/               # Knoten-Desktop-Schnittstelle
│   ├── guard/                  # Verfassungs- und Kettenstaatswächter
│   └── src/                    # Knotenhosting, RPC, Start und Lebenszyklus
├── runtime/
│   ├── genesis/             # Art der Weitergabe, Länderdaten, Identität, Gebühren und andere Regeln
│   ├── trade/crosschain/ # Übertragungsprotokoll und vorgelagerte AMM-Thin-Anpassung
│   ├── vote/           # Gemeinsame Abstimmungsmaschine
│   ├── entity/                 # Öffentliche und private Institutionen
│   ├── governance/             # Aktualisieren, zerstören und überprüfen Sie die Schlüsselverwaltung
│   └── issuance/               # Verschiedene Vertriebsmodule
├── onstate/                    # Plattformhost und institutionelles Geschäftsmodul
├── onapp/                      # Anwendungshost, persönliche Anwendung, private Institutionen und Tuyu-Module
├── assets/                     # readme/ Abbildungen und icons/ Produktsymbole
├── chains/                     # Dokumente zu den Kettenvorschriften jedes Landes
├── crates/                     # Gemeinsam genutzte Komponenten in diesem Lager
└── scripts/                    # Build, Laufzeitbereitstellung und Organisation der Ressourcenassemblierung der Plattform
```

### unterstützende Produkte

| Produkte | Positionierung |
|---|---|
| [BürgerApp · Bürger](https://github.com/crcfrcn/citizenapp) | iOS/Android vernetzte Lichtknoten, Hot Wallets, Identitäts- und Abstimmungsinteraktion |
| [CitizenWallet · CitizenWallet](https://github.com/crcfrcn/citizenwallet) | iOS-/Android-Offline-Kontoverwaltung, Überprüfung und Signierung |
| [CitizenSDK · Citizen-Softwarepaket](https://github.com/crcfrcn/citizensdk) | Gemeinsame Konten, Adressen, Signaturen, Light Clients und QR-Code-Scanfunktionen |
| [CitizenServe · CitizenServe](https://github.com/crcfrcn/citizenserve) | Unabhängiger Off-Chain-Service für mobile Endgeräte |
| [CC58](../../../cc58/) | Nationaler Kettenname, Adresspräfix, Währung, Genauigkeit, Schöpfungsidentität, RPC und andere Registrierungsinformationen |

### Aus dem Quellcode erstellen

Wählen Sie zunächst den zu übermittelnden Quellcode aus und bewahren Sie die Sperrdatei auf. Die Toolversion und die Plattformmatrix basieren auf [`scripts/config.mjs`](../../../scripts/config.mjs). Informationen zu nativen Abhängigkeiten und formalen Buildschritten finden Sie unter [GitHub Actions](../../../.github/workflows/). Die aktuelle Deklaration verwendet Rust `1.97.1`, Node.js `25.2.1`, Protobuf `35.0` und PostgreSQL `19.0`; Desktop-Builds erfordern außerdem den Compiler der entsprechenden Plattform, native Tauri-Abhängigkeiten und Paketierungstools.

Der Build-Eintrag lautet:

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**Wählen Sie jeweils einen Befehl aus, der Ihrem Build-Host und Ihrer CPU-Architektur entspricht.** Dies sind die Build-Einträge nach der Konfiguration von Abhängigkeiten. Nicht-native dedizierte Builds müssen das PostgreSQL-Verteilungsverzeichnis `CITIZENCHAIN_PG_DIST`, den Protoc-Pfad und andere Umgebungen gemäß dem entsprechenden Workflow vorbereiten; Die formale Signatur, Beglaubigung und Freigabe von macOS auf jeder Plattform nutzt die Workflow-Konfiguration. Das Produkt befindet sich unter `target/build/<平台>/artifact/`.

Das komplette Installationspaket besteht aus Skripten zum Zusammenstellen von Knoten, Frontends, OnState-Modulen und laufenden Ressourcen. Für spezifische Befehle für Entwicklung und Tests können Sie weiterhin [Knotenbeschreibung](../../../CitizenChainNode.md), [Laufzeitbeschreibung](../../../CitizenChainRuntime.md) und den entsprechenden Workflow anzeigen.

<a id="docs"></a>

## Dokumentennavigation

| Dokumentation | Inhalt lesen |
|---|---|
| [CitizenChain Weißbuch](../../../CitizenChainWhitepaper.md) | Projektkonzept, Design der Staatskette, Währungsausgabe, Identität, Governance und unterstützende Produkte |
| [CitizenChain Bereitstellungsliste](../../../CitizenChainDeployment.md) | National Fork-Anpassung, Erstellung, Knoten, RPC, Interoperabilität und Akzeptanz |
| [Knotenbeschreibung](../../../CitizenChainNode.md) | Knoten, Wallets, Mining, Institutionen und Desktop-Funktionen |
| [Laufzeitbeschreibung](../../../CitizenChainRuntime.md) | On-Chain-Identität, Vermögenswerte, Institutionen, Abstimmungen und öffentliche Regeln |
| [OnState Erklärung](../../../CitizenChainOnState.md) | Organisations-Workbench, Login, Position und Geschäftsabwicklung |

## Beteiligen Sie sich an der Entwicklung und Lizenzierung

Probleme können über [Issues](https://github.com/crcfrcn/citizenchain/issues) gemeldet und Verbesserungen über Pull Request eingereicht werden. Änderungen an Konten, Berechtigungen, Abstimmungen, Erstellung, Währung oder kettenübergreifenden Protokollen sollten mit den entsprechenden Dokumenten und der Akzeptanz synchronisiert und deren Kompatibilitätsbereich geklärt werden.

Der unabhängige Code **in diesem Lager übernimmt MIT**. Upstream-Komponenten, abgeleitete Modifikationen und kombinierte Distributionen behalten ihre jeweils geltenden Bedingungen, siehe [LICENSE](../../../LICENSE), [Apache-2.0](../../../LICENSE-APACHE-2.0) und [GPL-3.0](../../../LICENSE-GPL-3.0). Dank Polkadot SDK und verschiedenen Upstream-Open-Source-Projekten.

---

Bei dieser Übersetzung handelt es sich um eine maschinelle Übersetzung; Die Befehle, Pfade und Schnittstellennamen bleiben gleich und die technische Bedeutung unterliegt dem ursprünglichen Text in vereinfachtem Chinesisch. [简体中文](../../../README.md)
