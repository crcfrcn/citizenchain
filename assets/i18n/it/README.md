<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="Lingua"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="../en/README.md" lang="en" hreflang="en">English</a> · <a href="../de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="../fr/README.md" lang="fr" hreflang="fr">Français</a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es">Español</a> · <a href="../it/README.md" lang="it" hreflang="it"><strong>Italiano ✓</strong></a> · <a href="../pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="../vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="Logo CitizenChain">
</p>

# CitizenChain

I cittadini **partecipano alla governance, le regole sono implementate tramite protocolli e l'interoperabilità verificabile delle risorse viene raggiunta tra catene nazionali indipendenti.**

CitizenChain è un progetto blockchain sovrano open source per la cittadinanza, la valuta digitale e la governance pubblica. Scrive identità personali e istituzionali, permessi di lavoro, votazione delle proposte, emissione di risorse e regole di transazione nel protocollo on-chain e fornisce ingressi di elaborazione effettivi attraverso nodi e workbench istituzionali.

Basandosi sul concetto “i cittadini costruiscono il Paese e i cittadini governano il Paese”, il Libro bianco di China Chain si propone l’obiettivo di costruire una Repubblica Federale della Nazione Cinese libera e democratica. I paesi possono biforcare, mantenere e pubblicare in modo indipendente il proprio CitizenChain, impostare aree amministrative, istituzioni, votazioni, regole valutarie e tariffarie secondo i propri sistemi nazionali e collegare altre catene nazionali attraverso protocolli compatibili.

[Inizia](#start) · [Distribuisci i nodi](#deploy) · [Crea il tuo paese CitizenChain](#national) · [Architettura tecnica](#architecture) · [Navigazione del documento](#docs)

> Questo README introduce le funzionalità del codice sorgente del warehouse corrente. I servizi effettivamente disponibili dipendono dal pacchetto di installazione, dall'esecuzione del Runtime, dal supporto della versione del portafoglio e dallo stato di attivazione sulla catena. Il rilascio del software del nodo e l'aggiornamento dei protocolli on-chain vengono eseguiti separatamente.

![OnState gestisce il business tramite i nodi, i nodi gestiscono la rete e la verifica, e i runtime eseguono le regole on-chain; L'app mobile di supporto, il cold wallet e l'SDK sono ciascuno indipendente](architecture.svg)

## Inizia con il tuo scopo

| cosa vuoi fare | da dove cominciare |
|---|---|
| Usa il tuo portafoglio, trasferisci, controlla beni e commercia | [Scarica il nodo di installazione e inizia](#start); per il terminale mobile vedi anche [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| Partecipa alla sincronizzazione della rete, al salvataggio della cronologia o al mining | [Esegui un nodo](#deploy) |
| Gestire la registrazione, l'organizzazione, la posizione o la proposta commerciale | [Entra in gioco OnState](#onstate) |
| Emissione e distribuzione dello CitizenChain del paese | [Processo di distribuzione nazionale della catena](#national) |
| Comprendere la filosofia, il sistema monetario e le regole di governance | [Leggi il white paper](../../../CitizenChainWhitepaper.md) |
| Sviluppa nodi, moduli on-chain o attività istituzionali | [Visualizza architettura e divisione codice sorgente](#architecture) |

## Cosa vuole ottenere CitizenChain?

| bersaglio | Come raggiungere |
|---|---|
| Fornire ai cittadini un'identità on-chain verificabile | Utilizzare CID per identificare persone e istituzioni e mantenere il rapporto vincolante tra qualifiche di identità e conti di firma. |
| Lasciamo che le decisioni pubbliche siano prese secondo regole aperte | Il motore di voto condiviso gestisce proposte, qualifiche, istantanee della popolazione, conteggio dei voti e avanzamento di fase, mentre il modulo aziendale esegue le questioni dopo il superamento |
| Lasciare che l'organizzazione abbia chiari confini di autorizzazione | Determina l'autorità in base all'istituzione, alla posizione, alla posizione valida e al conto di firma corrente e gestisci più firme rispettivamente di istituzioni pubbliche, istituzioni private e individui. |
| Rendere verificabili le operazioni di emissione e finanziamento di valuta | Il runtime esegue l'emissione, la distruzione, le commissioni, le riserve e le regole di trasferimento e gli utenti interrogano i risultati sulla catena |
| Mantenere l’indipendenza di ciascun paese e raggiungere l’interoperabilità delle risorse | Ogni paese dispone di registri e governance indipendenti e i messaggi di asset cross-chain vengono verificati tramite la registrazione CC58, la certificazione di finalità e la certificazione di stato. |
| Proteggi le informazioni sull'identità e le chiavi private dell'account | L'ufficio di registrazione conserva i file completi dei nomi reali e registra lo stato di identità necessario sulla catena; la chiave privata è gestita dal corrispondente dispositivo di firma |

La valuta locale di China Chain è **GMB**, che attualmente è visualizzata in yuan e calcolata in fen (1/100 di yuan). Percorsi quali creazione, cittadinanza, nodo completo, banca di riserva provinciale ed emissione di risoluzione sono disciplinati rispettivamente dall'accordo; il sistema, i dettagli di emissione e le soglie di governance possono essere trovati nel white paper [Libro bianco](../../../CitizenChainWhitepaper.md). Altre catene nazionali stabiliscono le proprie valute e i propri sistemi secondo le proprie regole nazionali.

I meccanismi di emissione nativa di ogni CitizenChain nazionale emettono soltanto la propria valuta nativa e non prevedono token definiti dagli utenti. Le rappresentazioni di valute estere e le quote LP restano registrazioni del protocollo. L’emissione su catene esterne e i limiti all’emissione di token tramite contratti saranno progettati separatamente.

<a id="start"></a>

## Inizia: scarica, sincronizza, seleziona l'attività

### 1. Installa il pacchetto del nodo che corrisponde al tuo dispositivo

Aprire la pagina di rilascio ufficiale [Pagina ufficiale di rilascio](https://github.com/crcfrcn/citizenchain/releases) e selezionare l'allegato in base al nome della piattaforma e all'architettura della CPU. Il pacchetto di installazione del nodo include il programma nodo, il terminale desktop e i componenti di supporto richiesti da OnState.

| Piattaforma | Architettura della CPU | Pubblica allegato |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

Esegui il programma di installazione nel pacchetto dopo la decompressione su macOS; eseguire il programma di installazione su Windows; l'installazione Linux corrisponde a `.deb`. Il file `.wasm` nella versione `WASM` viene utilizzato per la distribuzione del runtime on-chain. Per l'uso quotidiano, seleziona il pacchetto di installazione del nodo nella tabella sopra.

### 2. Avviare il nodo e attendere la sincronizzazione

Aprire CitizenChain e confermare l'avvio nella home page di **→ Avvia nodo**. Controlla lo stato della connessione, l'altezza del blocco e l'altezza della conferma finale e attendi la sincronizzazione del nodo.

Il logo del paese in alto riflette l'effettiva catena di corsa; il menu della lingua nell'angolo in alto a destra viene utilizzato per cambiare la lingua dell'interfaccia. Il software, i regolamenti della catena e le informazioni sulla valuta locale di China Chain corrispondono alla rete CN.

### 3. Seleziona un account e gestisci l'attività

| portale desktop | Principali operazioni |
|---|---|
| **Home** | Seleziona il portafoglio delle transazioni, visualizza l'indirizzo e il saldo e invia trasferimenti in valuta locale su questa catena |
| **Transazione cross-chain** | Seleziona la catena ricevente per gestire il trasferimento delle risorse o gestisci lo stesso scambio di portafoglio nell'attuale catena di detenzione. |
| **record di transazione** | Controlla lo stato di conferma e i risultati dell'esecuzione dopo l'invio |
| **estrazione mineraria** | Controlla lo stato del mining e la potenza di calcolo del nodo e configura il metodo di partecipazione secondo necessità |
| **Comitato di riserva nazionale/Comitato di riserva provinciale/Banca di riserva provinciale** | Il personale autorizzato gestisce i corrispondenti servizi di governance organizzativa |
| **OnState** | Avvia e apri la piattaforma di business istituzionale |
| **Impostare** | Visualizza la modalità nodo, la chiave, l'account premio e le impostazioni relative all'autenticazione del dispositivo |
| **Libro Bianco/Costituzione Civile** | Leggi la filosofia del progetto e le regole pubbliche |

L'account freddo può aggiungere l'indirizzo nella gestione del portafoglio e **CitizenWallet (CitizenWallet)** scansiona la richiesta di firma, la rivede offline e restituisce la firma; l'ingresso della firma a caldo è autorizzato secondo il processo di certificazione dei dispositivi esistente. Le modalità di creazione, importazione e firma dell'account sono soggette alle funzionalità supportate dal wallet utilizzato e dalla fase di firma on-chain.

**La creazione del portafoglio e l'ottenimento della cittadinanza vengono gestiti separatamente.** La registrazione del cittadino viene completata tramite un ufficio di registrazione autorizzato; le qualifiche di voto devono inoltre soddisfare regole quali validità dell'identità, vincolo dell'account, ambito di voto e istantanee della proposta.

### 4. Rivedi, firma e visualizza il risultato finale

Quando gestisci fondi o attività di gestione, controlla la catena, il conto, il beneficiario, l'importo, la commissione e l'azione specifica, quindi segui le istruzioni per completare la firma. Dopo l'invio, controlla i risultati nel record della transazione o nella pagina della proposta; "Inviata" significa che la transazione è stata inviata e la sua effettiva efficacia è soggetta all'esecuzione on-chain e alla conferma finale.

<a id="onstate"></a>

### Personale istituzionale: inserire OnState

Sul nodo **OnState → avvia OnState**, fare clic sulla voce della pagina per aprire il workbench nel browser di sistema. Quando ti connetti per la prima volta, segui le istruzioni dell'interfaccia per completare le impostazioni di connessione attendibile, utilizza il tuo portafoglio per scansionare il codice QR per accedere, quindi seleziona l'organizzazione e la posizione per la quale disponi di una posizione valida.

| modulo | Scopo principale |
|---|---|
| Registro | All'attività sono collegati la registrazione dei cittadini, il passaporto elettronico, la registrazione dell'organizzazione, la nomina del lavoro e del personale, ecc |
| Yuan legislativo | Biblioteca giuridica, proposte legislative, voto rappresentativo e risultati di fase |
| Yuan giudiziario | Organizzazione, posizione, personale e banco di lavoro contabile, nonché ingressi aziendali aperti in base alle autorizzazioni |
| Istituzioni private | Le informazioni, le posizioni, gli account e i servizi esclusivi a cui si accede di questa organizzazione |

La piattaforma apre le funzioni in base all'autorizzazione sulla catena. Il file completo del nome reale viene archiviato localmente nel registro e le questioni che implicano modifiche sulla catena vengono firmate dal portafoglio e verificate da Runtime. Per i dettagli vedere la descrizione [OnState spiegazione](../../../CitizenChainOnState.md).

## Trasferimento cross-chain e scambio sullo stesso portafoglio

![Ogni paese mantiene CitizenChain indipendente, utilizzando CC58 per localizzare il peer e collegarsi tramite messaggi e prove; I trasferimenti e gli scambi vengono effettuati separatamente](national-networks.svg)

| | Trasferimento a catena incrociata | "Scambio a catena incrociata" nell'interfaccia |
|---|---|---|
| cosa vuoi fare | Trasferisci una risorsa su un conto ricevente su un'altra catena | Scambia una valuta che possiedi con un'altra valuta |
| Esempio | 100 GMB di catena cinese → portafoglio di pagamento di una catena di un altro paese | Utilizzo GMB nella catena attuale per scambiare asset in USD che sono stati accettati sulla catena. |
| Beni ricevuti | Mantieni l'identità della risorsa emessa originariamente, 100 GMB sono ancora GMB | Ottieni valute diverse, l'importo è determinato dalla quotazione e dal limite di firma nel pool |
| Luogo di esecuzione | Catena di avvio, catena di ricezione, attraverso la catena di emissione di asset quando necessario | Il pool di fondi AMM dell'attuale catena di detenzione, restituito allo stesso conto di firma |
| Premessa | Protocolli compatibili, registrazione completa, RPC disponibili, certificati di finalità e stato | Attività accettate, pool di fondi, liquidità, saldi e limiti quantitativi effettivi |

Dopo aver selezionato la catena ricevente nella pagina per il trasferimento multicatena, il nodo prepara automaticamente la registrazione necessaria secondo RPC**della catena in**CC58. Dopo che l'utente ha completato la firma della transazione, il nodo continua a consegnare il certificato, confermare l'arrivo e regolare il conto; aderire alla catena di emissione solo quando è richiesta la partecipazione alla catena di emissione. Gli utenti completano l'operazione tramite la firma esistente e l'interfaccia di query senza eseguire programmi di inoltro aggiuntivi.

Per i trasferimenti rifiutati o non ricevuti alla scadenza, il capitale verrà rimborsato secondo la prova on-chain verificata dal protocollo; le spese di consegna riscosse dopo la corretta trasmissione verranno trattenute secondo le regole originali. Quando la rete viene interrotta o la catena di destinazione interrompe la conferma finale, l'attività deve comunque attendere dati verificabili e i tempi locali non possono sostituire il certificato di rimborso. Mantieni il nodo in esecuzione per continuare l'elaborazione e, dopo il riavvio, le attività firmate verranno ripristinate dal registro persistente locale.

Per lo scambio, utilizzare il pool di capitale e la quotazione dell'attuale catena di detenzione, ed è necessario confermare l'importo minimo ricevuto o l'importo massimo speso. L'accuratezza della valuta e le commissioni vengono lette in base alla catena e all'asset corrispondenti e il tasso di cambio cambia con la riserva.

<a id="deploy"></a>

## Esegui un nodo

Connettiti alla catena nazionale esistente e utilizza il pacchetto di nodi pubblicato da questa catena per avere lo stesso regolamento della catena congelata **di**. Per creare una nuova catena nazionale, completare prima il processo di adattamento e creazione nazionale ](#national) nella sezione successiva di [.

### esecuzione da tavolo

Scarica il pacchetto di installazione e avvia il nodo nella home page per accedere al processo in esecuzione locale; preparare la connessione TLS RPC locale sul desktop. La sincronizzazione iniziale richiede il download e la verifica dei dati della catena e il tempo richiesto dipende dalla scala storica, dalle condizioni della rete e del disco.

Le impostazioni offrono due modalità del nodo. La scelta viene salvata e applicata al successivo avvio del nodo.

- **Archivio nodo completo (canon, predefinito)**: Conserva tutta la cronologia canonica e rimuove le diramazioni abbandonate.
- **Nodo completo potato (pruned)**: Conserva i dati degli ultimi 64 blocchi finalizzati per ridurre lo spazio su disco.

I servizi di interoperabilità che forniscono prove complete dello stato storico devono usare nodi completi di archivio.

### Linux/Esegui senza interfaccia

Installare innanzitutto lo `.deb` ufficiale corrispondente all'architettura e preparare la politica della catena congelata e il certificato RPC TLS della rete. L'RPC da riga di comando richiede la catena di certificati PEM con il percorso assoluto **e la chiave privata PKCS#8 DER**; per la preparazione specifica del certificato, vedere Elenco di controllo per la distribuzione [Checklist di implementazione Capitolo 5](../../../CitizenChainDeployment.md#chapter-5).

Successivamente, avvia un nodo di sincronizzazione dell'archivio e disattiva il mining di CPU e GPU. Per prima cosa sostituisci i tre `/absolute/path/...` con i tuoi percorsi di file assoluti e assicurati che la directory dei dati sia scrivibile dall'utente corrente:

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

La directory del paese per questo esempio è `$CC_BASE/citizenchain-cn/`. `--base-path` punta alla directory principale della directory del paese e l'ID del paese è determinato dalla regola della catena. Quando si esegue in background per un lungo periodo, i parametri di avvio verificati, l'ambiente e l'utente in esecuzione vengono scritti nel servizio di sistema e il responsabile del servizio supervisiona l'uscita e il riavvio.

| interfaccia | Esempio predefinito | Scopo |
|---|---|---|
| P2P | `30333`, trasmissione WSS | Scoperta dei nodi, propagazione in rete di blocchi e transazioni |
| RPC nativo | `https://127.0.0.1:9944` | Query del cliente e invio della transazione, utilizzando la connessione TLS del nodo |
| RPC HTTPS esterno | Distribuito e registrato dal paese | Fornire le funzionalità richieste di query, correzione di bozze e invio di transazioni a catene compatibili |
| OnState | Visualizzato dalla pagina della piattaforma | Portale aziendale istituzionale nel browser |

P2P e RPC hanno ciascuno i propri usi. Il backend cross-chain individua l'RPC peer secondo CC58, che viene verificato mediante verifica runtime su entrambe le estremità; l'ambito del metodo, il certificato e la policy di accesso dell'RPC pubblico sono configurati in base al documento di distribuzione.

Controllare dopo l'avvio**Hash di genesi effettivo, PeerId, stato di sincronizzazione e altezza di conferma finale**. La partecipazione a PoW può modificare il thread di mining, l'account premio e la configurazione della GPU supportata secondo necessità; anche il nodo istituzionale responsabile del voto definitivo GRANDPA deve importare la propria chiave autorizzata e completare la configurazione del servizio e dell'autorità on-chain. I nodi ordinari connessi alla rete non ottengono automaticamente la qualificazione al voto istituzionale.

<a id="national"></a>

## Crea il tuo paese CitizenChain

I team tecnici in ogni paese eseguono il fork, sviluppano, creano e rilasciano pacchetti di installazione in modo indipendente. Condividere protocolli di interoperabilità compatibili mantenendo la creazione, i conti, i registri e i sistemi indipendenti del Paese.

1. **determina il sistema nazionale.** Imposta aree amministrative, tipi di organizzazione, posizioni, posizioni, autorità, soglie di voto, emissione, distruzione e tariffe e prepara il libro bianco, la costituzione e il contenuto della piattaforma organizzativa del paese.
2. **Selezionare l'identità nazionale e adattare il codice.** Selezionare le informazioni di registrazione CC58 in base al codice paese; completare l'adattamento nazionale delle regole aziendali, della directory dell'organizzazione, della piattaforma e dei test nel proprio Fork.
3. **genera e blocca la creazione.** prepara l'account iniziale, l'autorità, la chiave pubblica e il saldo del paese, genera le regole della catena del paese, controlla l'hash di creazione e la radice dello stato e distribuisce lo stesso `chains/citizenchain-xx.json` a tutti i nodi.
4. Nodo di distribuzione **e piattaforma organizzativa.** utilizza directory di dati, identità di rete, porte e certificati indipendenti per completare la sincronizzazione, la finalità, la firma e l'accettazione dell'autorità istituzionale.
5. **interoperabilità di registrazione e accettazione.** Registrare completamente la catena nazionale e l'RPC in CC58, confermare che il runtime effettivamente in esecuzione su ciascuna catena interoperabile include registrazione e protocolli compatibili e verificare i trasferimenti tra catene, i rimborsi alla scadenza e l'inoltro necessario della catena di emissione.
6. **viene rilasciato e mantenuto in modo indipendente.** salva il codice sorgente, il pacchetto del nodo, il runtime, le specifiche della catena e il record di accettazione corrispondenti e gestisce gli aggiornamenti successivi in ​​base alle regole di governance nazionale.

Il codice paese è responsabile della selezione dello stato di registrazione; le regioni amministrative, le istituzioni, le autorità e i sistemi valutari sono ancora determinati dall’attuazione nazionale. Gli aggiornamenti CC58 entrano in vigore con la consegna del software e del runtime corrispondenti; l'accesso alle catene esistenti presuppone la stipula del contratto e la prova di accettazione. La registrazione a catena è un accesso tecnico e l’identità ufficiale e i diritti civili del Paese sono confermati secondo il sistema nazionale.

Per il percorso completo di modifica, generazione della creazione, comando di distribuzione e passaggi di accettazione, vedere l'elenco di distribuzione [CitizenChain elenco di distribuzione](../../../CitizenChainDeployment.md). La CLI riservata `crosschain-relay` può essere utilizzata per funzionamento, manutenzione e diagnosi indipendenti; il percorso di elaborazione automatica dei trasferimenti desktop correnti è mostrato sopra.

<a id="architecture"></a>

## Architettura tecnica e divisione del lavoro nel codice sorgente

### I quattro componenti principali di questo repository

| Direttorio | Oggetto | Responsabilità e principali tecnologie |
|---|---|---|
| [`node/`](../../../node/) | Programma Nodo Nodo | Ruggine, libp2p, RocksDB; Generazione di blocchi PoW, cablaggio delle finalità GRANDPA, guardia della costituzione e guardia del nodo; Tauri/React desktop |
| [`runtime/`](../../../runtime/) | Runtime Tempo di esecuzione | Basato su Polkadot SDK/FRAME, utilizza WASM per implementare regole di identità, conto, asset, emissione, istituzione, voto, legislazione e governance |
| [`onstate/`](../../../onstate/) | OnState Sulla Cina | Rust/Axum, PostgreSQL, React; banco di lavoro organizzativo modulare, login, gestione aziendale e gestione dei dati locali |
| [`onapp/`](../../../onapp/) | Applicazioni on-chain OnApp | Host condiviso, applicazione personale, spazio di lavoro per le istituzioni private e moduli aziendali Tuyu |

PoW è responsabile della generazione dei blocchi e NONNO è responsabile della conferma finale. Le transazioni dell'account nativo adottano regole di firma in base alla fase on-chain: sr25519 e ML-DSA-65 sono supportati nella fase di genesi e ML-DSA-65 viene utilizzato nel runtime; portafogli e nodi devono corrispondere alle regole della fase della catena di destinazione.

Il progetto è anche collegato alle transazioni compatibili con Ethereum e RPC. I portafogli, gli strumenti contrattuali e i metodi di chiamata pertinenti devono verificare le funzionalità supportate dal runtime corrente.

### Continua a posizionare e raggiungere

```text
citizenchain/
├── node/
│   ├── exchange/               # Trasferimenti tra catene, scambi e consultazione dei risultati di esecuzione
│   │   ├── transfer/           # Messaggistica mirata, prova di consegna, fatturazione e rimborsi
│   │   └── exchange/           # Stesso scambio di portafoglio e quotazione della catena attuale
│   ├── frontend/               # Interfaccia desktop del nodo
│   ├── guard/                  # Costituzione e guardie statali a catena
│   └── src/                    # Hosting dei nodi, RPC, avvio e ciclo di vita
├── runtime/
│   ├── genesis/             # Tipo di condivisione, dati nazionali, identità, tariffe e altre regole
│   ├── trade/crosschain/ # Protocollo di trasferimento e adattamento sottile AMM a monte
│   ├── vote/           # Motore di voto condiviso
│   ├── entity/                 # Istituzioni pubbliche e private
│   ├── governance/             # Aggiorna, distruggi e verifica la gestione delle chiavi
│   └── issuance/               # Vari moduli di distribuzione
├── onstate/                    # Host della piattaforma e modulo aziendale istituzionale
├── onapp/                      # Host applicativo, applicazione personale, istituzioni private e moduli Tuyu
├── assets/                     # readme/ illustrazioni e icons/ icone del prodotto
├── chains/                     # Documenti di regolamentazione della catena di ciascun paese
├── crates/                     # Componenti condivisi in questo magazzino
└── scripts/                    # Creazione, distribuzione runtime e assemblaggio delle risorse della piattaforma organizzativa
```

### prodotti di supporto

| Prodotti | Posizionamento |
|---|---|
| [CitizenApp · Cittadino](https://github.com/crcfrcn/citizenapp) | Nodi luminosi in rete iOS/Android, hot wallet, identità e interazione di voto |
| [Portafoglio Citizen · CitizenWallet](https://github.com/crcfrcn/citizenwallet) | Gestione, revisione e firma degli account offline iOS/Android |
| [CitizenSDK · Pacchetto software Citizen](https://github.com/crcfrcn/citizensdk) | Account condivisi, indirizzi, firme, client leggeri e funzionalità di scansione di codici QR |
| [CitizenServe · CitizenServe](https://github.com/crcfrcn/citizenserve) | Servizio fuori catena indipendente per terminali mobili |
| [CC58](../../../cc58/) | Nome della catena nazionale, prefisso dell'indirizzo, valuta, accuratezza, identità di creazione, RPC e altre informazioni di registrazione |

### Costruisci dalla fonte

Per prima cosa seleziona il codice sorgente da inviare e conserva il file di blocco. La versione dello strumento e la matrice della piattaforma sono basate su [`scripts/config.mjs`](../../../scripts/config.mjs). Per le dipendenze native e i passaggi di compilazione formale, vedere [GitHub Actions](../../../.github/workflows/). La dichiarazione attuale utilizza Rust `1.97.1`, Node.js `25.2.1`, Protobuf `35.0` e PostgreSQL `19.0`; le build desktop richiedono anche il compilatore della piattaforma corrispondente, dipendenze native di Tauri e strumenti di packaging.

La voce di compilazione è:

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**Seleziona un comando alla volta che corrisponda all'host di build e all'architettura della CPU.** Queste sono le voci di build dopo la configurazione delle dipendenze. Le build dedicate non native devono preparare la directory di distribuzione PostgreSQL `CITIZENCHAIN_PG_DIST`, il percorso Protoc e altri ambienti in base al flusso di lavoro corrispondente; La firma formale, l'autenticazione e il rilascio di macOS su ciascuna piattaforma utilizzano la configurazione del flusso di lavoro. Il prodotto si trova in `target/build/<平台>/artifact/`.

Il pacchetto di installazione completo è costituito da script per assemblare nodi, front-end, moduli OnState e risorse in esecuzione. Per comandi specifici per lo sviluppo e il test, è possibile continuare a visualizzare [Descrizione del nodo](../../../CitizenChainNode.md), [Descrizione del runtime](../../../CitizenChainRuntime.md) e il flusso di lavoro corrispondente.

<a id="docs"></a>

## Navigazione del documento

| Documentazione | Leggi il contenuto |
|---|---|
| [CitizenChain white paper](../../../CitizenChainWhitepaper.md) | Concept del progetto, progettazione della catena sovrana, emissione di valuta, identità, governance e prodotti di supporto |
| [CitizenChain elenco di distribuzione](../../../CitizenChainDeployment.md) | Adattamento, creazione, nodo, RPC, interoperabilità e accettazione del National Fork |
| Descrizione nodo [Descrizione del nodo](../../../CitizenChainNode.md) | Nodi, portafogli, mining, istituzioni e funzioni desktop |
| [Descrizione del runtime](../../../CitizenChainRuntime.md) | Identità on-chain, asset, istituzioni, voto e regole pubbliche |
| [OnState spiegazione](../../../CitizenChainOnState.md) | Workbench organizzativo, login, posizione ed elaborazione aziendale |

## Partecipare allo sviluppo e alle licenze

I problemi possono essere segnalati tramite [Issues](https://github.com/crcfrcn/citizenchain/issues) e i miglioramenti inviati tramite Pull Request. Le modifiche che riguardano account, autorizzazioni, voto, creazione, valuta o protocolli cross-chain dovrebbero essere sincronizzate con i documenti e l'accettazione corrispondenti e il loro ambito di compatibilità dovrebbe essere chiarito.

Il codice indipendente **in questo magazzino adotta MIT**. I componenti upstream, le modifiche derivate e le distribuzioni combinate mantengono i rispettivi termini applicabili, vedere [LICENSE](../../../LICENSE), [Apache-2.0](../../../LICENSE-APACHE-2.0) e [GPL-3.0](../../../LICENSE-GPL-3.0). Grazie a Polkadot SDK e vari progetti open source upstream.

---

Questa traduzione è un traduttore automatico; i comandi, i percorsi e i nomi delle interfacce rimangono gli stessi e il significato tecnico è soggetto al testo originale in cinese semplificato. [简体中文](../../../README.md)
