<!-- readme-language-menu:start -->
<div align="right">
<p>
<img src="../../readme/language.svg" width="18" height="18" alt="Langue"> <a href="../../../README.md" lang="zh-CN" hreflang="zh-CN">简体中文</a> · <a href="../zh-TW/README.md" lang="zh-TW" hreflang="zh-TW">繁體中文</a> · <a href="../en/README.md" lang="en" hreflang="en">English</a> · <a href="../de/README.md" lang="de" hreflang="de">Deutsch</a> · <a href="../fr/README.md" lang="fr" hreflang="fr"><strong>Français ✓</strong></a> · <a href="../ja/README.md" lang="ja" hreflang="ja">日本語</a> · <a href="../ko/README.md" lang="ko" hreflang="ko">한국어</a> · <a href="../hi/README.md" lang="hi" hreflang="hi">हिन्दी</a> · <a href="../th/README.md" lang="th" hreflang="th">ไทย</a> · <a href="../id/README.md" lang="id" hreflang="id">Bahasa Indonesia</a> · <a href="../ar/README.md" lang="ar" hreflang="ar">العربية</a> · <a href="../es/README.md" lang="es" hreflang="es">Español</a> · <a href="../it/README.md" lang="it" hreflang="it">Italiano</a> · <a href="../pt/README.md" lang="pt" hreflang="pt">Português</a> · <a href="../ru/README.md" lang="ru" hreflang="ru">Русский</a> · <a href="../tr/README.md" lang="tr" hreflang="tr">Türkçe</a> · <a href="../vi/README.md" lang="vi" hreflang="vi">Tiếng Việt</a>
</p>
</div>
<!-- readme-language-menu:end -->

<p align="center">
  <img src="../../../assets/readme/citizenchain.png" width="104" alt="Logo CitizenChain">
</p>

# CitoyenChain · CitizenChain

Les citoyens **participent à la gouvernance, les règles sont mises en œuvre par des protocoles et une interopérabilité vérifiable des actifs est réalisée entre les chaînes nationales indépendantes.**

CitizenChain est un projet de blockchain souverain open source pour la citoyenneté, la monnaie numérique et la gouvernance publique. Il écrit les identités personnelles et institutionnelles, les autorisations de travail, le vote des propositions, l'émission d'actifs et les règles de transaction dans le protocole en chaîne, et fournit des entrées de traitement réelles via des nœuds et un établi institutionnel.

Basé sur le concept « les citoyens construisent le pays et les citoyens gouvernent le pays », le livre blanc China Chain propose l'objectif de construire une République fédérale libre et démocratique de la nation chinoise. Les pays peuvent créer, maintenir et publier indépendamment leur propre CitizenChain, définir les zones administratives, les institutions, les règles de vote, de monnaie et de frais en fonction de leurs propres systèmes nationaux et connecter d'autres chaînes nationales via des protocoles compatibles.

[Commencez](#start) · [Déployer les nœuds](#deploy) · [Créez votre propre pays CitizenChain](#national) · [Architecture technique](#architecture) · [Navigation dans les documents](#docs)

> Ce README présente les fonctionnalités du code source de l'entrepôt actuel. Les services réellement disponibles dépendent du package d'installation, de l'exécution du Runtime, de la version du portefeuille prise en charge et de l'état d'activation en chaîne. La sortie du logiciel du nœud et la mise à niveau des protocoles en chaîne sont effectuées séparément.

![OnState gère les affaires via les nœuds, les nœuds gèrent le réseau et la vérification, et les runtimes exécutent des règles on-chain ; L’application mobile supportée, le portefeuille froid et le SDK sont chacun indépendants](architecture.svg)

## Commencez par votre objectif

| que veux-tu faire | par où commencer |
|---|---|
| Utilisez votre portefeuille, transférez, vérifiez vos actifs et échangez | [Téléchargez le nœud d’installation et commencez](#start) ; pour le terminal mobile, voir aussi [CitizenApp](https://github.com/crcfrcn/citizenapp) |
| Participer à la synchronisation du réseau, à la sauvegarde de l'historique ou au minage | [Exécuter un nœud](#deploy) |
| Gérer les affaires d'inscription, d'organisation, de poste ou de proposition | [Entrez OnState](#onstate) |
| Émission et déploiement du CitizenChain du pays | [Processus de déploiement de la chaîne nationale](#national) |
| Comprendre la philosophie, le système monétaire et les règles de gouvernance | [Lisez le livre blanc](../../../CitizenChainWhitepaper.md) |
| Développer des nœuds, des modules en chaîne ou des affaires institutionnelles | [Afficher l’architecture et la division du code source](#architecture) |

## Que veut réaliser CitizenChain ?

| cible | Comment y parvenir |
|---|---|
| Donnez aux citoyens une identité vérifiable en chaîne | Utilisez le CID pour identifier les personnes et les institutions et maintenir la relation contraignante entre les qualifications d'identité et les comptes de signature. |
| Que les décisions publiques soient exécutées selon des règles ouvertes | Le moteur de vote partagé gère les propositions, les qualifications, les instantanés de la population, le décompte des votes et l'avancement des étapes, et le module commercial exécute les questions après leur réussite. |
| Laissez l'organisation avoir des limites d'autorisation claires | Déterminez l'autorité en fonction de l'institution, du poste, du poste valide et du compte de signature actuel, et gérez respectivement plusieurs signatures d'institutions publiques, d'institutions privées et de particuliers. |
| Rendre l’émission de devises et les opérations de financement vérifiables | Le runtime exécute les règles d'émission, de destruction, de frais, de réserves et de transfert, et les utilisateurs interrogent les résultats sur la chaîne. |
| Conserver l’indépendance de chaque pays et parvenir à l’interopérabilité des actifs | Chaque pays dispose de registres indépendants et d'une gouvernance indépendante, et les messages d'actifs inter-chaînes sont vérifiés par l'enregistrement CC58, la certification de finalité et la certification de statut. |
| Protéger les informations d'identité et les clés privées du compte | Le bureau d'enregistrement conserve des fichiers complets de noms réels et enregistre le statut d'identité nécessaire sur la chaîne ; la clé privée est gérée par le dispositif de signature correspondant |

La monnaie locale de China Chain est **GMB**, qui est actuellement affichée en yuans et calculée en fen (1/100 de yuan). Les voies telles que la création, le citoyen, le nœud complet, la banque de réserve provinciale et l'émission de résolution sont régies respectivement par l'accord ; le système, les détails d'émission et les seuils de gouvernance sont disponibles dans le livre blanc [Livre blanc](../../../CitizenChainWhitepaper.md). D'autres chaînes nationales définissent leurs propres monnaies et systèmes selon leurs propres règles nationales.

Les mécanismes d’émission native de chaque CitizenChain nationale émettent uniquement sa propre monnaie native, sans émission de jetons définis par les utilisateurs. Les représentations de monnaies étrangères et les parts LP restent des écritures du protocole. L’émission sur des chaînes externes et les restrictions à l’émission de jetons par contrat seront conçues séparément.

<a id="start"></a>

## Commencez : téléchargez, synchronisez, sélectionnez une entreprise

### 1. Installez le package de nœuds qui correspond à votre appareil

Ouvrez la page de version officielle de [Page officielle de la sortie](https://github.com/crcfrcn/citizenchain/releases) et sélectionnez la pièce jointe en fonction du nom de la plate-forme et de l'architecture du processeur. Le package d'installation du nœud comprend le programme de nœud, le terminal de bureau et les composants de support requis par OnState.

| Plateforme | Architecture du processeur | Publier une pièce jointe |
|---|---|---|
| macOS | Apple Silicon / ARM64 | `citizenchain-macOS-v*.zip` |
| Windows | x86-64 | `citizenchain-Windows-v*.exe` |
| LinuxARM | ARM64 | `citizenchain-LinuxARM-v*.deb` |
| LinuxAMD | x86-64 | `citizenchain-LinuxAMD-v*.deb` |

Exécutez le programme d'installation dans le package après décompression sur macOS ; exécutez le programme d'installation sous Windows ; l'installation Linux correspond à `.deb`. Le fichier `.wasm` de la version `WASM` est utilisé pour la livraison du runtime en chaîne. Pour une utilisation quotidienne, veuillez sélectionner le package d'installation du nœud dans le tableau ci-dessus.

### 2. Démarrez le nœud et attendez la synchronisation

Ouvrez CitizenChain et confirmez le démarrage sur la page d'accueil de **→ Démarrer le nœud**. Vérifiez l'état de la connexion, la hauteur du bloc et la hauteur de confirmation finale, et attendez la synchronisation des nœuds.

Le logo du pays en haut reflète la véritable chaîne en cours d'exécution ; le menu de langue dans le coin supérieur droit est utilisé pour changer la langue de l'interface. Le logiciel, les réglementations de la chaîne et les informations sur la devise locale de China Chain correspondent au réseau CN.

### 3. Sélectionnez un compte et gérez vos affaires

| portail de bureau | Principales opérations |
|---|---|
| **Accueil** | Sélectionnez le portefeuille de transaction, affichez l'adresse et le solde, et envoyez des virements en devise locale sur cette chaîne |
| **Transaction inter-chaînes** | Sélectionnez la chaîne de réception pour gérer le transfert d'actifs ou gérez le même échange de portefeuille dans la chaîne de détention actuelle. |
| Enregistrement de transaction **** | Vérifiez l'état de confirmation et les résultats d'exécution après la soumission |
| **exploitation minière** | Vérifiez l'état du minage et la puissance de calcul du nœud, et configurez la méthode de participation si nécessaire |
| **Comité national de réserve/Comité provincial de réserve/Banque de réserve provinciale** | Le personnel autorisé gère les services de gouvernance organisationnelle correspondants |
| **OnState** | Démarrer et ouvrir la plateforme commerciale institutionnelle |
| **Ensemble** | Afficher les paramètres liés au mode nœud, à la clé, au compte de récompense et à l'authentification de l'appareil |
| **Livre blanc / Constitution civile** | Lire la philosophie du projet et les règles publiques |

Le compte froid peut ajouter l'adresse dans la gestion du portefeuille, et **CitizenWallet (CitizenWallet)** scanne la demande de signature, l'examine hors ligne et renvoie la signature ; l'entrée de signature chaude est autorisée selon le processus de certification des appareils existant. Les méthodes de création de compte, d'importation et de signature sont soumises aux fonctions supportées par le portefeuille utilisé et à l'étape de signature en chaîne.

**La création d'un portefeuille et l'obtention de la citoyenneté sont traitées séparément.** L'enregistrement des citoyens s'effectue par l'intermédiaire d'un bureau d'enregistrement agréé ; les qualifications de vote doivent également respecter des règles telles que la validité de l'identité, la liaison du compte, la portée du vote et les instantanés de la proposition.

### 4. Examinez, signez et consultez le résultat final

Lors du traitement de fonds ou d'activités de gestion, vérifiez la chaîne, le compte, le bénéficiaire, le montant, les frais et l'action spécifique, puis suivez les instructions pour compléter la signature. Après la soumission, vérifiez les résultats sur le relevé de transaction ou la page de proposition ; « Soumis » signifie que la transaction a été envoyée et que l'efficacité réelle est soumise à l'exécution en chaîne et à la confirmation finale.

<a id="onstate"></a>

### Personnel institutionnel : saisissez OnState

Sur le nœud **OnState → démarrez OnState**, cliquez sur l'entrée de la page pour ouvrir l'atelier dans le navigateur système. Lors de votre première connexion, suivez les invites de l'interface pour compléter les paramètres de connexion fiables, utilisez votre portefeuille pour scanner le code QR pour vous connecter, puis sélectionnez l'organisation et le poste pour lesquels vous avez un poste valide.

| modules | Objectif principal |
|---|---|
| Registre | L'enregistrement des citoyens, le passeport électronique, l'enregistrement de l'organisation, la nomination du travail et du personnel, etc. ont été liés à l'entreprise |
| Yuan législatif | Bibliothèque juridique, propositions législatives, vote représentatif et résultats d'étape |
| Yuan judiciaire | Workbench d'organisation, de poste, de personnel et de compte, ainsi que les entrées commerciales ouvertes selon les autorisations |
| Institutions privées | Les informations, les postes, les comptes et les services exclusifs accédés à cette organisation |

La plateforme ouvre des fonctions selon l'autorisation sur la chaîne. Le fichier complet du nom réel est stocké localement dans le registre, et les problèmes impliquant des modifications sur la chaîne sont signés par le portefeuille et vérifiés par Runtime. Pour plus de détails, voir la description de [OnState explication](../../../CitizenChainOnState.md).

## Transfert inter-chaînes et échange sur le même portefeuille

Les pays ![Chaque pays maintient une CitizenChain indépendante, utilisant CC58 pour localiser le pair et se connecter via des messages et des preuves ; Les transferts et échanges sont effectués séparément](national-networks.svg)

| | Transfert inter-chaînes | "Échange inter-chaînes" dans l'interface |
|---|---|---|
| ce que tu veux faire | Transférer un actif vers un compte récepteur sur une autre chaîne | Échangez une devise que vous détenez contre une autre devise |
| Exemple | 100 GMB de chaîne chinoise → portefeuille de paiement d'une chaîne d'un autre pays | J'utilise GMB dans la chaîne actuelle pour échanger des actifs en USD qui ont été acceptés sur la chaîne. |
| Actifs reçus | Conservez l'identité de l'actif initialement émis, 100 GMB sont toujours GMB | Obtenez différentes devises, le montant est déterminé par la limite de cotation et de signature dans le pool |
| Lieu d'exécution | Chaîne d'initiation, chaîne de réception, via la chaîne d'émission d'actifs si nécessaire | Le pool de fonds AMM de la chaîne de détention actuelle, renvoyé sur le même compte de signature |
| Prémisse | Protocoles compatibles, enregistrement complet, RPC disponibles, certificats de finalité et de statut | Actifs acceptés, pools de fonds, liquidités, soldes et limites de quantité effectives |

Après avoir sélectionné la chaîne de réception sur la page de transfert inter-chaînes, le nœud prépare automatiquement l'enregistrement nécessaire selon le RPC**de la chaîne dans**CC58. Une fois que l'utilisateur a signé la transaction, le nœud continue de délivrer le certificat, de confirmer l'arrivée et de régler le compte ; ne rejoignez la chaîne d’émission que lorsque la participation à la chaîne d’émission est requise. Les utilisateurs effectuent l'opération via l'interface de signature et de requête existante sans exécuter de programmes de relais supplémentaires.

Pour les virements rejetés ou non reçus à l'expiration, le principal sera remboursé selon la preuve en chaîne vérifiée par le protocole ; les frais de livraison perçus après une transmission réussie seront conservés selon les règles d'origine. Lorsque le réseau est interrompu ou que la chaîne cible arrête la confirmation finale, la tâche doit encore attendre des données vérifiables et le timing local ne peut pas remplacer le certificat de remboursement. Laissez le nœud en cours d'exécution pour poursuivre le traitement et après le redémarrage, les tâches signées seront restaurées à partir du journal persistant local.

Pour échanger, utilisez le pool de capitaux et la cotation de la chaîne de détention actuelle, et vous devez confirmer le montant minimum reçu ou le montant maximum dépensé. La précision des devises et les frais sont lus en fonction de la chaîne et de l'actif correspondant, et le taux de change change avec la réserve.

<a id="deploy"></a>

## Exécuter un nœud

Connectez-vous à la chaîne nationale existante et utilisez le package de nœuds publié par cette chaîne pour avoir la même réglementation de chaîne gelée **que**. Pour créer une nouvelle chaîne nationale, terminez d'abord le processus national d'adaptation et de création ](#national) dans la section suivante de [.

### exécution sur ordinateur

Téléchargez le package d'installation et démarrez le nœud sur la page d'accueil pour accéder au processus en cours d'exécution local ; préparez la connexion RPC TLS locale sur le bureau. La synchronisation initiale nécessite le téléchargement et la vérification des données de la chaîne, et le temps requis dépend de l'échelle historique, des conditions du réseau et du disque.

Les paramètres proposent deux modes de nœud. Le choix est enregistré et prend effet au prochain démarrage du nœud.

- **Archive de nœud complet (canon, par défaut)**: Conserve tout l’historique canonique et supprime les branches abandonnées.
- **Nœud complet élagué (pruned)**: Conserve les données des 64 derniers blocs finalisés pour réduire l’espace disque.

Les services d’interopérabilité fournissant des preuves d’état historiques complètes doivent utiliser des nœuds complets d’archive.

### Linux / Exécuter sans interface

Installez d'abord le `.deb` officiel correspondant à l'architecture et préparez la politique de chaîne gelée et le certificat RPC TLS du réseau. La ligne de commande RPC nécessite la chaîne de certificats PEM avec le chemin absolu **et la clé privée PKCS#8 DER** ; pour une préparation de certificat spécifique, consultez la liste de contrôle de déploiement [Liste de contrôle du déploiement Chapitre 5](../../../CitizenChainDeployment.md#chapter-5).

Ensuite, démarrez un nœud de synchronisation d’archives et désactivez l’exploration du CPU et du GPU. Remplacez d'abord les trois `/absolute/path/...` par vos propres chemins de fichiers absolus et assurez-vous que le répertoire de données est accessible en écriture par l'utilisateur actuel :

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

Le répertoire national de cet exemple est `$CC_BASE/citizenchain-cn/`. `--base-path` pointe vers le répertoire parent du répertoire de pays et l'ID de pays est déterminé par la règle de chaîne. Lors d'une exécution prolongée en arrière-plan, les paramètres de démarrage vérifiés, l'environnement et l'utilisateur en cours d'exécution sont écrits dans le service système, et le gestionnaire de services supervise la sortie et le redémarrage.

| interface | Exemple par défaut | Objectif |
|---|---|---|
| P2P | `30333`, transmission WSS | Découverte de nœuds, propagation réseau des blocs et des transactions |
| RPC natif | `https://127.0.0.1:9944` | Requête client et soumission de transaction, à l'aide de la connexion TLS du nœud |
| RPC HTTPS externe | Déployé et enregistré par le pays | Fournir les capacités requises de requête, de relecture et de soumission de transactions aux chaînes compatibles |
| OnState | Affiché par la page de la plateforme | Portail d'affaires institutionnel dans le navigateur |

P2P et RPC ont chacun leur utilité. Le backend inter-chaîne localise le RPC homologue conformément à CC58, qui est vérifié par vérification d'exécution aux deux extrémités ; la portée de la méthode, le certificat et la politique d'accès du RPC public sont configurés en fonction du document de déploiement.

Vérifier après le démarrage**Hachage de genèse réel, PeerId, état de synchronisation et hauteur de confirmation finale**. Participer à PoW peut ajuster le fil de minage, le compte de récompense et la configuration GPU prise en charge selon les besoins ; le nœud institutionnel responsable du vote définitif de GRANDPA doit également importer sa clé autorisée et compléter la configuration du service et de l'autorité en chaîne. Les nœuds ordinaires connectés au réseau n'obtiennent pas automatiquement les qualifications de vote institutionnel.

<a id="national"></a>

## Créez votre propre pays CitizenChain

Les équipes techniques de chaque pays créent, développent, construisent et publient indépendamment des packages d'installation. Partagez des protocoles d’interopérabilité compatibles tout en maintenant la création, les comptes, les grands livres et les systèmes indépendants du pays.

1. **détermine le système national.** Définir les zones administratives, les types d'organisation, les postes, les positions, les autorités, les seuils de vote, l'émission, la destruction et les taux, et préparer le livre blanc du pays, la constitution et le contenu de la plateforme d'organisation.
2. **Sélectionnez l'identité nationale et adaptez le code.** Sélectionnez les informations d'enregistrement CC58 par code de pays ; complétez l'adaptation nationale des règles commerciales, du répertoire de l'organisation, de la plateforme et des tests dans votre propre Fork.
3. **génère et fige la création.** prépare le compte initial, l'autorité, la clé publique et le solde du pays, génère les règles de chaîne du pays, vérifie le hachage de création et la racine d'état et distribue le même `chains/citizenchain-xx.json` à tous les nœuds.
4. Nœud de déploiement et plateforme d'organisation **.** utilise des répertoires de données indépendants, des identités réseau, des ports et des certificats pour compléter la synchronisation, la finalité, la signature et l'acceptation de l'autorité institutionnelle.
5. Interopérabilité d’enregistrement et d’acceptation **.** Enregistrez complètement la chaîne nationale et le RPC dans CC58, confirmez que le moteur d'exécution exécuté sur chaque chaîne interopérable inclut un enregistrement et des protocoles compatibles, et vérifiez les transferts entre chaînes, les remboursements à l'expiration et le transfert de chaîne d'émission nécessaire.
6. **est publié et maintenu indépendamment.** enregistre le code source correspondant, le package de nœuds, le runtime, la spécification de la chaîne et l'enregistrement d'acceptation, et gère les mises à niveau ultérieures conformément aux règles de gouvernance nationales.

Le code du pays est responsable de la sélection du statut d'enregistrement ; les régions administratives, les institutions, les autorités et les systèmes monétaires sont toujours déterminés par la mise en œuvre nationale. Les mises à jour CC58 prennent effet avec la livraison du logiciel et du runtime correspondants ; L'accès aux chaînes existantes nécessite la conclusion de l'accord et une preuve d'acceptation. L'enregistrement en chaîne est un accès technique, et l'identité officielle et les droits civils du pays sont confirmés selon le système national.

Pour connaître le chemin de modification complet, la génération de création, la commande de déploiement et les étapes d'acceptation, voir la liste de déploiement [CitizenChain liste de déploiement](../../../CitizenChainDeployment.md). La CLI réservée `crosschain-relay` peut être utilisée pour un fonctionnement, une maintenance et un diagnostic indépendants ; le chemin de traitement automatique des transferts de bureau actuels est indiqué ci-dessus.

<a id="architecture"></a>

## Architecture technique et répartition du travail du code source

### Les quatre composants principaux de ce dépôt

| Annuaire | Sujet | Responsabilités et principales technologies |
|---|---|---|
| [`node/`](../../../node/) | Programme de nœud Nœud | Rust, libp2p, RocksDB ; Génération de blocs PoW, câblage de finalité GRANDPA, garde de constitution et garde de nœud ; Bureau Tauri / React |
| [`runtime/`](../../../runtime/) | Durée d'exécution Runtime | Basé sur Polkadot SDK/FRAME, utilisant WASM pour mettre en œuvre les règles d'identité, de compte, d'actif, d'émission, d'institution, de vote, de législation et de gouvernance |
| [`onstate/`](../../../onstate/) | OnState surChine | Rust/Axum, PostgreSQL, React ; établi organisationnel modulaire, connexion, gestion commerciale et gestion des données locales |
| [`onapp/`](../../../onapp/) | Applications sur chaîne OnApp | Hôte commun, application personnelle, espace de travail pour les institutions privées et modules métier Tuyu |

PoW est responsable de la génération des blocs et GRANDPA est responsable de la confirmation finale. Les transactions de compte natif adoptent des règles de signature en fonction de l'étape en chaîne : sr25519 et ML-DSA-65 sont pris en charge lors de l'étape de genèse et ML-DSA-65 est utilisé lors de l'exécution ; les portefeuilles et les nœuds doivent correspondre aux règles d'étape de la chaîne cible.

Le projet est également connecté aux transactions et RPC compatibles Ethereum. Les portefeuilles, outils contractuels et méthodes d'appel concernés doivent vérifier les capacités prises en charge par le runtime actuel.

### Continuer à se positionner et à réaliser

```text
citizenchain/
├── node/
│   ├── exchange/               # Transferts inter-chaînes, échanges et consultation des résultats d’exécution
│   │   ├── transfer/           # Messagerie ciblée, preuve de livraison, facturation et remboursements
│   │   └── exchange/           # Même échange de portefeuille et cotation de la chaîne actuelle
│   ├── frontend/               # Interface de bureau du nœud
│   ├── guard/                  # Constitution et chaîne des gardes de l'État
│   └── src/                    # Hébergement de nœuds, RPC, démarrage et cycle de vie
├── runtime/
│   ├── genesis/             # Type de partage, données du pays, identité, frais et autres règles
│   ├── trade/crosschain/ # Protocole de transfert et adaptation fine AMM en amont
│   ├── vote/           # Moteur de vote partagé
│   ├── entity/                 # Institutions publiques et privées
│   ├── governance/             # Mettre à niveau, détruire et vérifier la gestion des clés
│   └── issuance/               # Divers modules de distribution
├── onstate/                    # Hébergeur de plateforme et module métier institutionnel
├── onapp/                      # Hôte d’applications, application personnelle, institutions privées et modules Tuyu
├── assets/                     # readme/ illustrations et icons/ icônes du produit
├── chains/                     # Documents de réglementation de la chaîne de chaque pays
├── crates/                     # Composants partagés dans cet entrepôt
└── scripts/                    # Construction, livraison du runtime et assemblage des ressources de la plateforme d'organisation
```

### produits de support

| Produits | Positionnement |
|---|---|
| [CitizenApp · Citoyen](https://github.com/crcfrcn/citizenapp) | Nœuds lumineux en réseau iOS/Android, portefeuilles chauds, identité et interaction de vote |
| [Portefeuille citoyen · CitizenWallet](https://github.com/crcfrcn/citizenwallet) | Gestion, révision et signature de comptes hors ligne iOS/Android |
| [CitizenSDK · Progiciel citoyen](https://github.com/crcfrcn/citizensdk) | Comptes partagés, adresses, signatures, clients légers et capacités de numérisation de code QR |
| [CitizenServe · CitizenServe](https://github.com/crcfrcn/citizenserve) | Service hors chaîne indépendant pour les terminaux mobiles |
| [CC58](../../../cc58/) | Nom de la chaîne nationale, préfixe d'adresse, devise, exactitude, identité de création, RPC et autres informations d'enregistrement |

### Construire à partir des sources

Sélectionnez d’abord le code source à soumettre et conservez le fichier de verrouillage. La version de l'outil et la matrice de plate-forme sont basées sur [`scripts/config.mjs`](../../../scripts/config.mjs). Pour les dépendances natives et les étapes de génération formelles, consultez [GitHub Actions](../../../.github/workflows/). La déclaration actuelle utilise Rust `1.97.1`, Node.js `25.2.1`, Protobuf `35.0` et PostgreSQL `19.0` ; Les versions de bureau nécessitent également le compilateur de la plate-forme correspondante, les dépendances natives Tauri et les outils de packaging.

L'entrée de construction est :

```sh
node scripts/build.mjs macos
node scripts/build.mjs windows
node scripts/build.mjs linux-arm
node scripts/build.mjs linux-amd
```

**Sélectionnez une commande à la fois qui correspond à votre hôte de build et à l'architecture de votre processeur.** Il s'agit des entrées de build après la configuration des dépendances. Les versions dédiées non natives doivent préparer le répertoire de distribution PostgreSQL `CITIZENCHAIN_PG_DIST`, le chemin Protoc et d'autres environnements en fonction du flux de travail correspondant ; La signature formelle, la notarisation et la publication de macOS sur chaque plateforme utilisent la configuration du workflow. Le produit se trouve à `target/build/<平台>/artifact/`.

Le package d'installation complet comprend des scripts pour assembler des nœuds, des frontaux, des modules OnState et des ressources en cours d'exécution. Pour les commandes spécifiques pour le développement et les tests, vous pouvez continuer à afficher [Description du nœud](../../../CitizenChainNode.md), [Description de l’exécution](../../../CitizenChainRuntime.md) et le flux de travail correspondant.

<a id="docs"></a>

## Navigation dans les documents

| Documentation | Lire le contenu |
|---|---|
| [CitizenChain livre blanc](../../../CitizenChainWhitepaper.md) | Concept du projet, conception de la chaîne souveraine, émission de devises, identité, gouvernance et produits de support |
| [CitizenChain liste de déploiement](../../../CitizenChainDeployment.md) | Adaptation, création, nœud, RPC, interopérabilité et acceptation de National Fork |
| Description du nœud [Description du nœud](../../../CitizenChainNode.md) | Nœuds, portefeuilles, minage, institutions et fonctions de bureau |
| [Description de l’exécution](../../../CitizenChainRuntime.md) | Identité en chaîne, actifs, institutions, vote et règles publiques |
| [OnState explication](../../../CitizenChainOnState.md) | Workbench d'organisation, connexion, position et traitement commercial |

## Participer au développement et aux licences

Les problèmes peuvent être signalés via [Issues](https://github.com/crcfrcn/citizenchain/issues) et les améliorations soumises via Pull Request. Les modifications impliquant les comptes, les autorisations, le vote, la création, la devise ou les protocoles inter-chaînes doivent être synchronisées avec les documents et l'acceptation correspondants, et leur portée de compatibilité doit être clarifiée.

Le code indépendant **dans cet entrepôt adopte MIT**. Les composants en amont, les modifications dérivées et les distributions combinées conservent leurs conditions applicables respectives, voir [LICENSE](../../../LICENSE), [Apache-2.0](../../../LICENSE-APACHE-2.0) et [GPL-3.0](../../../LICENSE-GPL-3.0). Grâce au SDK Polkadot et à divers projets open source en amont.

---

Cette traduction est une traduction automatique ; les commandes, chemins et noms d'interface restent les mêmes et la signification technique est soumise au texte original en chinois simplifié. [简体中文](../../../README.md)
